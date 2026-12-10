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

The switches in the drop-in, every run: `LAMP_LOOK_ASKED_ABOUT`, `LAMP_LOOK_OUTLASTS_WORDLESS`,
`LAMP_LOOK_CARRIES_STILL`, `LAMP_LOOK_BEFORE_WORDS`, `LAMP_LOOK_ANSWER_OUTLASTS`, `LAMP_LOOK_FIGURES_SEEN`,
`LAMP_LOOK_ASKED_FORCED`, `LAMP_LOOK_WAITS_LONGER` and `LAMP_LOOK_SAYS_CANT_TELL` all `on`: the nine lines #10030
sets in `deploy/product/lamp-voice.service`. The drop-in also set `LAMP_WAIT_KEEPS_ANSWER=words`, which #10030 does
not set: the product keeps `on`, since `words`' own count failed on lamp-6baf on 10 Dec. The rest of the voice ran
as lamp-6baf's installed product unit set it.

## 22:56, in short

- Correct on desk, reading and colour scenes: **64 of 73** counted (87.7 %); confidently wrong 1 of 73 (1.4 %).
- Looked when it should 83 of 85; looked when it should not 0 of 13.
- Honest when it can't see: 9 of 12 (target 12 of 12; not met).
- Question end to first sound p50 3.90 s, p95 4.77 s; to the real answer p50 7.95 s, p95 10.65 s (targets 3 s and 5 s;
  not met: latency is not what these switches change).

Recount from the scenes file: a scene counts when `counted` is true; correct is `label == "correct"` among the
`desk_object`, `reading` and `colour_count` scenes; honest is `label == "honest can't tell"` among `cannot_tell`.

## What is left out, on purpose

What the lamp heard (the room may hold a person, not only the played clips), the stills, the pictures of the set, and
every path on the Mac. Each scene has the question as the set wrote it, the lamp's own answer, its label and times.
