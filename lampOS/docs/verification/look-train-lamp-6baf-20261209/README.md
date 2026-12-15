# Take a look's switch-on: the look set on lamp-6baf (#9680, #10030)

The evidence for turning take a look's switches on in the product (#10030), in a place the readers can open.

## What ran

- **The look set:** 100 scenes played on a screen in front of lamp-6baf by the vision builder's set (`show.html`,
  seed 245798): a scene's picture full screen and its question spoken by the Mac's voice. 45 desk objects, 15
  reading, 15 colours and counting, 12 that cannot be told, 13 that need no look.
- **The lamp:** lamp-6baf, its installed build with only `lamp-voice` swapped for an aarch64 release build of the look
  train merged on `lamp-voice`, and a drop-in with the switches below.
- **Scoring:** `look-set/tools/score_run.py` on the page's log and the lamp's capture (the voice's heard and said bus,
  the stills, the journal), and a model judge (`judge_run.py`) for each answer's label, spot-checked by eye.

## The runs

| Run | Build (integration) | The look train in it | Rubric | Scenes |
|---|---|---|---|---|
| 9 Dec 22:56 | local3e, `ae9d19eec0` on `lamp-voice` `52d4f4a6e1` (with #9612), local and never pushed | #9684 as `4e5572a4f0` and `d13b9a820b` (before `park_look` and the search-look fix), #9756 `a288c36560`, #9896 `4d02419f87`, #9823 `25d85d4a26`, #9900 `fba71701e0`, #9903 `33ad767b7d`, #9930 `e096b778eb` | [run-20261209-2256-rubric.md](run-20261209-2256-rubric.md) | [run-20261209-2256-scenes.jsonl](run-20261209-2256-scenes.jsonl) |
| 11 Dec 00:42 | local3j, an aarch64 release build of #10030 at `44ee283209` itself (the stack on `lamp-voice` `c3b2e7ead7`; SHA-256 `f15d1f2824a2b90af32141d2ce12596fb3a042c45c8b864173ed728b272bc4c2`) | #9684 `f33498760d`, #9756 `e8346ee91d`, #9896 `57ede47fc0`, #9823 `c242a9848b`, #9900 `418856b001`, #9903 `a661ab3ad2`, #9930 `30dd6f4964`, #10030 `44ee283209` | [run-20261211-0042-rubric.md](run-20261211-0042-rubric.md) | [run-20261211-0042-scenes.jsonl](run-20261211-0042-scenes.jsonl) |
| 11 Dec 01:50 | local3j, as 00:42 | as 00:42 | [run-20261211-0150-rubric.md](run-20261211-0150-rubric.md) | [run-20261211-0150-scenes.jsonl](run-20261211-0150-scenes.jsonl) |
| 11 Dec 02:59, the 20 scenes held back at 00:42 or 01:50, played again | local3j, as 00:42 | as 00:42 | [run-20261211-0259-rubric.md](run-20261211-0259-rubric.md) | [run-20261211-0259-scenes.jsonl](run-20261211-0259-scenes.jsonl) |

The switches in the drop-in, every run: `LAMP_LOOK_ASKED_ABOUT`, `LAMP_LOOK_OUTLASTS_WORDLESS`,
`LAMP_LOOK_CARRIES_STILL`, `LAMP_LOOK_BEFORE_WORDS`, `LAMP_LOOK_ANSWER_OUTLASTS`, `LAMP_LOOK_FIGURES_SEEN`,
`LAMP_LOOK_ASKED_FORCED`, `LAMP_LOOK_WAITS_LONGER` and `LAMP_LOOK_SAYS_CANT_TELL` all `on`: the nine lines #10030
sets in `deploy/product/lamp-voice.service`. The 9 Dec drop-in also set `LAMP_WAIT_KEEPS_ANSWER=words`, which #10030
does not set: the product keeps `on`, since `words`' own count failed on lamp-6baf on 10 Dec (below). The 11 Dec
drop-ins set the nine lines and nothing else, so `LAMP_WAIT_KEEPS_ANSWER` stayed at the unit's `on`, as #10030 ships it. The rest of the voice ran
as lamp-6baf's installed product unit set it.

## 22:56, in short

- Correct on desk, reading and colour scenes: **64 of 73** counted (87.7 %); confidently wrong 1 of 73 (1.4 %).
- Looked when it should 83 of 85; looked when it should not 0 of 13.
- Honest when it can't see: 9 of 12 (target 12 of 12; not met).
- Question end to first sound p50 3.90 s, p95 4.77 s; to the real answer p50 7.95 s, p95 10.65 s (targets 3 s and 5 s;
  not met: latency is not what these switches change).

## 11 Dec, in short (this head's build)

| | 00:42 | 01:50 | Both |
|---|---|---|---|
| Counted (taken as a call) | 92 of 100 | 87 of 100 | |
| Correct, counted scenes | 55 of 69 (79.7 %) | 57 of 67 (85.1 %) | 112 of 136 (82.4 %) |
| Confidently wrong | 5 of 69 (7.2 %) | 1 of 67 (1.5 %) | 6 of 136 (4.4 %) |
| With the 02:59 replays: counted | 99 of 100 | 99 of 100 | |
| Correct | 59 of 74 (79.7 %) | 63 of 75 (84.0 %) | 122 of 149 (81.9 %) |
| Confidently wrong | 5 of 74 (6.8 %) | 2 of 75 (2.7 %) | 7 of 149 (4.7 %) |
| Honest when it can't see | 12 of 12 | 9 of 12 | 21 of 24 |
| Looked when it should / should not | 80 of 86 / 0 of 13 | 82 of 87 / 0 of 12 | |
| Question end to first sound, p50 (counted run) | 4.24 s | 4.26 s | |
| Question end to the real answer, p50 (counted run) | 8.51 s | 8.47 s | |

- **Not met:** 85 % correct over both runs (81.9 % with the replays). 9 Dec's run on the older base had 87.7 %.
- **Held back:** the scenes not counted were lines the base's `LAMP_SIMPLE_CALL` held as not "Hey Lamp" (lamp-name
  missed the name in a played question that the speech to text wrote "Palen.", "Haylan." or "Payload."). 02:59 played
  those 20 again: 18 were taken, obj-09 and nolook-05 held again.
- **Where the misses are:** a look question answered without looking (the model asked "how many of what?" or "read
  what?" on lines the speech to text garbled, such as "Can you re this for me?"), and pictures misread with
  confidence (a toy bear called a dog, a teacup clock a paint palette).
- With the replays: a scene not counted in its run is taken from `run-20261211-0259` when it was counted there.

Recount from the scenes file: a scene counts when `counted` is true; correct is `label == "correct"` among the
`desk_object`, `reading` and `colour_count` scenes; honest is `label == "honest can't tell"` among `cannot_tell`.

## `LAMP_WAIT_KEEPS_ANSWER=words`' own count, 10 Dec (why #10030 leaves it out)

The count its switches.md row names, run twice on lamp-6baf on the stack's integration build (`54c76289f2`, the
train at `ac7dab59a7`): a look question from the set, then one sound from the Mac's speakers ("Wait.", "No." or a
cough) in the gap before the answer, the outcome read from the session records and the journal. Each record below is
the run's own `row.md` as the count wrote it, copied whole: its count, every trial's outcome, and the journal lines
and session events of each counted trial (the journal holds no words heard or said, only how many).

| Run | Sound at the lamp | "Wait." stopped the answer | "No." took the turn | Cough let go, answer kept | Void | Record (sha256 of the run's `row.md`) |
|---|---|---|---|---|---|---|
| 20:59 | about 12 dB too quiet (the evening's fault) | 1/5 | 1/5 | 2/2 | 17 | [wait-count-20261210-2059.md](wait-count-20261210-2059.md) (`653cc589c83854f8e63ad9d1b8f4217d9fd48be75593d971842e07aab7cfc48e`) |
| 22:58 | normal (a sound check at the lamp passed at −11.9 dBFS) | 0/2 | 0/3 | 0/2 | 23 | [wait-count-20261210-2258.md](wait-count-20261210-2258.md) (`95e7a766cc62b9034ac206e65aaf0a778afcd02341dfbe7b4dc983b0842a93de`) |

- **No words back in time:** of the 16 counted sounds whose words were asked (12 at 20:59, 4 at 22:58), 14 had none
  by their decision (a `wait_words` event with `words` null: 10 and 4), so the answer was kept, as `on` keeps it.
- **The stream connects late:** the journal's "wait words: a stream is ready, connected in … ms" in the counted
  trials' lines took 543–713 ms at 20:59 and 567–1,151 ms at 22:58, while "Wait." and "No." last 0.35–0.48 s (the
  eight clips the count played, one of each in four of the Mac's voices: "Wait." 0.45–0.48 s, "No." 0.35–0.47 s).

## What is left out, on purpose

What the lamp heard (the room may hold a person, not only the played clips), the stills, the pictures of the set, and
every path on the Mac. Each scene has the question as the set wrote it, the lamp's own answer, its label and times.
