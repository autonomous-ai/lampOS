Lines 26-47, 101-134 and 162-184 of lamp-vision-evals data/attention-climb-20261208/RESULTS.md, verbatim.

## Results

| Rule | Desk talk caught | Desk silent read speaking | AMI held out: caught / false | AMI train: caught / false | GRID | AVA: caught / false |
|---|---|---|---|---|---|---|
| Today's product read | 16/31 (52%)* | 3 (+2 unlabelled)/377 | 82.2% / 9.1% | 62.8% / 14.5% | 120/120 | 59.1% / 18.0% |
| LAMP_EYES_SPEAKING_LIPS (#9638) | 27/31 | 6 (+15)/377 | 58.7% / 15.4% | 33.8% / 16.7% | 112/120 | 57.6% / 18.0% |
| Product, gated on heard | 16/31 | 0/377 | 82.2% / 7.7% | 62.8% / 11.4% | 119/120 | – |
| Lips, gated on heard | 27/31 | 0/377 | 58.7% / 13.3% | 33.8% / 13.2% | 112/120 | – |
| **Chosen: heard + (product or lips)** | **28/31 (90%)** | **0/377** | **86.7% / 16.1%** | 64.2% / 19.2% | 119/120 | **74.2% / 18.0%** |
| Heard + (product or lips), relaxed (θ 0.010, turn 60°, eyes 12 px) | 29/31 | 0/377 | 92.1% / 21.6% | 73.1% / 27.6% | 120/120 | – |

\* The replay's own states: 14/31. The mirror reads 2 rows more.

**The chosen rule, desk by session** (talk caught; silent wrong): solo 4/5 and 0, exam 5/5 and 0, live fix 7/8 and 0,
two person 12/13 and 0. Today's product: 0/5, 1/5, 4/8 and 9/13.

**What was tried and dropped:**
- **Persistence:** k of m looks, (2,2), (2,3) or (3,4). Fewer catches and no lower AMI false (`search1.txt`).
- **Normalising each face's mouth to its own baseline:** a running median or p75 over 5 minutes. Look-level AUC fell
  from 0.81 to 0.71–0.75.
- **The mouth against the room's loudness at the eyes' 4 looks a second:** AMI's mixed headset audio, correlated
  over 2–4 s windows. AUC 0.52, against 0.85 for the mouth's movement alone. Syllables don't show at 4 Hz.

[...]

## 8 Dec evening: ONE_FACE after #9796's independent review (`tools/attention_climb/oneface_v2.py`, `oneface-v2.txt`)

**The review found ONE_FACE's safeguards never triggered:**
- the turn check (≤ 90°) can't fail, since `yaw_deg` is never over 90 and an unmeasured turn passed;
- the 0.0005 floor is below the mesh's own jitter;
- it skipped the mesh read's refusals (small, turned, jitter, head moving).

So in effect the one near face was "speaking" for every heard line.

**The rule now:**
- the window was judged on the mesh (every refusal passed);
- the turn was measured and is ≤ 40°;
- the mouth moved ≥ 0.002.

**The floor, from the data** (desk 2–4 Dec, fit windows):
- a silent face's movement is 0.0023 at p50, 0.0111 at p90 and 0.0138 at p95 (n 615);
- a talking face's is 0.0006 at p10 and only 0.0038 at p50 (n 435).

No floor separates still from talking at desk resolution. 0.002 is the silent median. It isn't a stillness test.

**The numbers** (the replays as recorded; #9639's STEADY-from-unit re-run is pending):

| Rule | Desk caught | Desk silent wrong | AMI seated, chosen-from: caught / false | AMI held-out: caught / false |
|---|---|---|---|---|
| #9796 HEARD | 28 / 31 | 0 / 377 | 64.2 / 19.2 | 86.7 / 16.1 |
| ONE_FACE before the review | 31 / 31 | 0 / 377 | 99.1 / 80.8 | 99.9 / 88.1 |
| ONE_FACE v2, floor 0 | 31 / 31 | 0 / 377 | 71.6 / 53.0 | 90.5 / 68.3 |
| **ONE_FACE v2, floor 0.002 (shipped)** | **30 / 31** | **0 / 377** | **70.7 / 40.3** | **90.2 / 47.7** |
| ONE_FACE v2, floor 0.004 | 29 / 31 | 0 / 377 | 69.1 / 31.3 | 89.6 / 33.6 |
| ONE_FACE v2, floor 0.0138 (silent p95) | 28 / 31 | 0 / 377 | 64.7 / 19.9 | 86.9 / 16.8 |

**At the desk** (quiet room, one person), ONE_FACE v2 still reaches the goal's caught bar: 30/31 = 97%, 0 false.

**The TV / speakerphone / off-camera case** stays far over 2% false: 47.7% held out. ONE_FACE's guessed yes is now `from: heard` and never anchors `LAMP_REMEMBER_SPEAKER`.

[...]

## 8 Dec, 17:00: every number re-measured on #9639's fixed replay (`tools/attention_fix_20261208/`)

**Why:** #9639's independent review found the attention replay built its speaking judge from the replay's own
environment, never `--unit`, and judged with a hand copy of `bus_out::message_observed`. Fixed on #9639
(`63fcea52e2`): the switches come from the unit (or the environment), the replay calls the eyes' own
`message_observed` and `mesh::meshed_order`, and `--attention on` is refused without `LAMP_EYES_SPEAKING`.

**The re-run:**
- All 68 replays were re-run with the fixed build: the desk's 4 sessions and AMI 24, AVA 3 and GRID 3, each with the lips switch off and on.
- The build is local branch `scholes/attention-measure-local`: #9796 (with #9638) plus the fixed #9639.
- The switches come only from `unit-prod.service` (the product's `deploy/product/lamp-eyes.service`, STEADY on) or `unit-lips.service` (the same, plus `LAMP_EYES_SPEAKING_LIPS=on`). No `LAMP_*` came from the environment.
- The outputs are `replay-attention-fix-{prod,lips}` (desk) and `replay-fix-{off,lips}` (datasets).
- They were scored by the same tools, mirrored in `tools/attention_fix_20261208/mirror` to read them (`remeasure.py old|new`, `remeasure-{old,new}.txt`).

| Rule | Desk caught (of 31): old → fixed | Desk silent wrong (of 377): old → fixed | AMI held out caught / false: old → fixed | AMI train caught / false: old → fixed | AVA caught / false: old → fixed | Change |
|---|---|---|---|---|---|---|
| Today's product read (the replay's own states) | 14 → 14 | 2 (+1) → 2 (+1) | 81.1 / 8.4 → 81.1 / 8.4 | 61.7 / 13.8 → 61.7 / 13.8 | 59.1 / 18.0 → 59.1 / 18.0 | none |
| Today's product read (the mirror, as reported) | 16 → 16 | 3 (+2) → 3 (+2) | 82.2 / 9.1 → 82.2 / 9.1 | 62.8 / 14.5 → 62.8 / 14.5 | – | none |
| LAMP_EYES_SPEAKING_LIPS (#9638) | 27 → 27 | 6 (+15) → 6 (+15) | 58.7 / 15.4 → 58.7 / 15.4 | 33.8 / 16.7 → 33.8 / 16.7 | 57.6 / 18.0 → 57.6 / 18.0 | none |
| #9796 HEARD (heard + product or lips) | 28 → 28 | 0 → 0 | 86.7 / 16.1 → 86.7 / 16.1 | 64.2 / 19.2 → 64.2 / 19.2 | 74.2 / 18.0 → 74.2 / 18.0 | none |
| HEARD + ONE_FACE v2 (floor 0.002, turn 40°) | 30 → 30 | 0 → 0 | 90.2 / 47.7 → 90.2 / 47.7 | 70.7 / 40.3 → 70.7 / 40.3 | – | none |

**Why nothing moved:**
