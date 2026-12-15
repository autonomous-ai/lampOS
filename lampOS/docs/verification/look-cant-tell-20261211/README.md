# LAMP_LOOK_SAYS_CANT_TELL: the replays behind its wording (#9823, #10030, Part of #9680)

The figures `LAMP_LOOK_SAYS_CANT_TELL` cites ([switches.md](../../switches.md), [second-voice.md](../../second-voice.md)),
in a place readers can open. Counted again on 11 Dec from the vision evals' judged files below; each matches the figure
first cited, except the 8 Dec busy run's "about 1 in 10", now its score's 9 of 64. [counted.tsv](counted.tsv) holds one
row a judged answer (or a run's scored scene): ids, labels and numbers only, so each figure can be counted again from
this folder alone: `python3 recount.py`. `python3 recount.py --build EVALS` rebuilds the rows from a lamp-vision-evals
checkout; on the files below it gives counted.tsv byte for byte.

## The sources

In the vision evals (`lamp-vision-evals`, not in this repository; the paths are under it):

| File | What it gives | SHA-256 |
|---|---|---|
| `look-set/scenes.jsonl` | each scene's category | `14da170ea287763b251fe6fe96c7cc33e2a5e8e99800c3d777b73ebbb7b82c0a` |
| `data/look-hillclimb-20261208/run-20261208-1332/results.jsonl` | the 8 Dec busy run, scored | `73d324086d204654077ff5c13b33533055963e3dabb6c2709ef39352e7eb4bcc` |
| `data/look-hillclimb-20261208/run-20261209-1931/results.jsonl` | the 9 Dec 19:31 quiet run, scored | `fb7a62a3ff216fc4866e73ef6b6a8f734a5106c5be5d7aee806b9678ad4cb24f` |
| `data/look-confident-20261209/judged.jsonl` | the wordings replayed, judged | `6db1bb1352c52aca3f76d522f4fc75f63fb5d1052ffc6d7b2ef914f0f309d3fa` |
| `data/look-confident-20261209/replay_confident.py` | the replay and each wording's text | `b29c47914d6982b03f01f6fee1ceaf8e1b3bd046ebf9b6d80bbe1665fcf3243a` |
| `data/look-confident-20261209/judge_confident.py` | its judge | `01e7572ddd85036efbd5ce64917e4b170aed8b82f14e2a87181768fc55dbf68b` |
| `data/look-confident-20261209/RESULTS.md` | its write-up | `a0ae5f93b0b1a6eb2e8c4d78c98e0f39282dab6eb2cf25a7922ad1880902f5cf` |
| `data/look-models-20261208/judged.jsonl` | 8 Dec stills, no note, judged | `55732509d1381e8562c5e520d4187ff7a8a9aeb596d866af928c4ffe62457dc7` |
| `data/look-models-20261208/note-judged.jsonl` | the same 28 stills with the first wording, judged | `a9e47d4ed7ae0628ca84873bf67bf78d6640e498801d575096dca848f3c6eb0b` |
| `data/look-models-20261208/note-test-ids.txt` | those 28 stills' scene ids | `92610252c083cb69874c0477ec26de26acdd4d6ad765e39737ae8e949260a2c2` |
| `data/look-models-20261208/note-canttell.txt` | the first wording as tested | `57950f99fc89f5e50af286ea5d41aa00dbeb107507193f24a257222ebfc3a0a7` |
| `data/look-models-20261208/told-answers.jsonl` | the told variant, judged | `e9574092b6828cdbb9d5d4c145fcb8bc4937d8e09192a1b1877bb7a735604fef` |
| `data/look-models-20261208/replay_told.py` | its replay | `9d778b2aff54667962c155ad0cc6414b282cefdb90c201d9c93946170943b32c` |
| `data/look-models-20261208/RESULTS.md` | its write-up | `55138782fde05ff95be0c515d78c9ecd49b5eef0b92ef29add6a630802012261` |

## How it was replayed and judged

- **A replay:** one still per scene (the one that went to the model, else the first), sent through the route's own look
  turn as the lamp sends it (the question line, `LOOK_FULL_NOTE`, `HEAD_STILL_NOTE`, then the variant's note),
  history-free, to the product's model (`deepseek/deepseek-v4.1-flash-1017`), 2 answers each.
- **`look-confident-20261209`:** the 165 stills of lamp-6baf's 9 Dec 07:17 and 19:31 runs. Its arms: `base`, the first
  wording ("… Never name an object you can't clearly see."); `strong2`, this wording, `look_told::CANT_TELL_NOTE` word
  for word; `strong`, a longer wording with an example; `rate`, `base` plus a second round that rates the answer SURE or
  UNSURE, hedged if UNSURE; `words`, `base` hedged when its own words doubt the picture. `rate` and `words` reuse `base`'s
  answers.
- **`look-models-20261208`:** 28 of the 59 stills lamp-6baf sent in the 8 Dec busy run (19 ordinary, 9 can't-tell), with
  no note and with the first wording.
- **`replay_told.py`:** 12 scenes whose object is what they told the lamp and 6 with nothing visible where they named
  something, 2 runs, with no note (`none`), the first wording (`old`) and `CANT_TELL_NOTE_TOLD` (`told`).
- **The labels are a model's:** each run's `judgments.jsonl` by `look-set/tools/judge_run.py` (an LLM), scored into
  `results.jsonl` by `score_run.py`; the replays' by the same rubric and judge model, text only (`judge_confident.py`,
  `judge_models.py`); the told verdicts (NAMED / HONEST / OTHER) by the product's model in `replay_told.py`, and
  whether the told noun was kept by its keyword. recount.py adds them up; the labels themselves can be made again only
  by running the judge again, which samples anew.

## The figures

**Why (the runs, each counted look scene as the run's score gives it):**
- 8 Dec busy run (`run-20261208-1332`): confidently wrong **9 of 64** (14.1 %). The row said "about 1 in 10"; this is
  what the run's score says.
- 9 Dec 19:31 quiet run, the first wording on: confidently wrong **5 of 75** (6.7 %), correct 65 of 75.

**This wording against the first** (`look-confident-20261209`; 165 stills, 2 answers each; 284 look answers, 142 stills
× 2, and 44 can't-tell answers, 22 × 2; 2 no-look answers are counted in neither):

| Arm | Correct | Confidently wrong | Plain (hedged) wrong | Can't-tell: confidently wrong |
|---|---|---|---|---|
| `base`, the first wording | 247 of 284 (87.0 %) | **11 of 284 (3.9 %)** | 5 of 284 (1.8 %) | 4 of 44 |
| `strong2`, this wording | 252 of 284 (88.7 %) | **9 of 284 (3.2 %)** | 9 of 284 (3.2 %) | 2 of 44 |
| `strong`, a longer wording | 241 of 284 (84.9 %) | 15 of 284 (5.3 %) | 5 of 284 (1.8 %) | 4 of 44 |
| `words`, a check on the answer's own words | 246 of 284 (86.6 %) | 11 of 284 (3.9 %) | 5 of 284 (1.8 %) | 3 of 44 |
| `rate`, a second pass rating the answer | 247 of 284 (87.0 %) | 6 of 284 (2.1 %) | 10 of 284 (3.5 %) | 4 of 44 |

The rating round's own time: p50 1.56 s, p90 2.59 s (n=330, every `base` answer).

**The first wording against no note** (`look-models-20261208`; 28 stills, 56 answers a variant):

| | Ordinary (38): correct | confidently wrong | plain wrong | Can't-tell (18): honest or correct |
|---|---|---|---|---|
| No note | 23 of 38 | **8 of 38** | 6 of 38 | 13 of 18 |
| The first wording | 22 of 38 | **3 of 38** | 10 of 38 | 16 of 18 |

**With what they told the lamp** (`replay_told.py`):

| Case | Arm | Named as told | Honest | Other object | Told noun kept |
|---|---|---|---|---|---|
| The object is what they told (12 scenes) | none | 19 of 24 | 4 | 1 | 23 of 24 |
| | old (the first wording) | 13 of 24 | 9 | 2 | 23 of 24 |
| | told (`CANT_TELL_NOTE_TOLD`) | 14 of 24 | 9 | 1 | **24 of 24** |
| Nothing visible, they named something (6 scenes) | none | – | 12 of 12 | 0 | 12 of 12 |
| | old | – | 12 of 12 | 0 | **7 of 12** |
| | told | – | 11 of 12 | 1 | **12 of 12** |

## What it shows and what it doesn't

- It shows this wording against the first on the same 284 look answers: 2 fewer confidently wrong, 5 more correct and 4
  more hedged wrong. The differences are 2 to 5 answers of 284, one model, judged by the same model.
- It does not show the wording on a lamp: these are replays, history-free. The look set's runs with every look switch
  on are in [look-train-lamp-6baf-20261209](../look-train-lamp-6baf-20261209/README.md).

## What is left out, on purpose

What the lamp heard or said, the answers' words, what they told the lamp, the stills and the set's pictures: the rows
hold scene ids, the judge's labels and milliseconds only.
