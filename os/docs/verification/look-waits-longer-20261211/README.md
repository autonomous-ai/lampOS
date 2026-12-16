# LAMP_LOOK_WAITS_LONGER: the look turns that ended at 5 s (#9930, Part of #9680)

The figures `LAMP_LOOK_WAITS_LONGER` cites ([switches.md](../../switches.md), [second-voice.md](../../second-voice.md)),
in a place readers can open. Counted again on 11 Dec from the two lamp journals below; each matches the figure first
cited. [look-turns.tsv](look-turns.tsv) holds one row a look turn, numbers only, so each figure can be counted again
from this folder alone: `python3 recount.py`.

## The runs

Two runs of the look set (100 scenes, seed 245798) on lamp-6baf, in a quiet room, on the hill-climb's integration build
of the look train (`/opt/lampOS/voice/row-look/lamp-voice`), without this switch:

| Run | Journal (in the vision evals, `data/look-hillclimb-20261208/`) | SHA-256 |
|---|---|---|
| 9 Dec 07:17 | `run-20261209-0717/look-eval-1796775463448/journal.txt` | `0656624fc2069a8afa216cad2fbdef4a5d8670677482e37af2106be019bc769a` |
| 8 Dec 19:01 ("the night before") | `run-20261208-1901/look-eval-1796731299477/journal.txt` | `cdc0a14bbd011a6ae99da7dadd967749682794c1bb5fc726c3175ac8435ee24f` |

The drop-ins differ: 07:17 also had `LAMP_LOOK_ANSWER_OUTLASTS` and `LAMP_LOOK_SAYS_CANT_TELL` on (each run's
`on-look.txt`). Neither journal is in this repository.

## How a look turn is counted

- **A look turn:** a request the journal says a picture went with (`the lamp looked: a picture of N bytes went with
  request R`).
- **Began:** its round 1 logged `request R chat round 1 first event in N ms` (the chat's first token); that N is the
  first token. A percentile is the sorted values' entry at index ⌊q·n⌋.
- **Not begun in 5 s:** `request R look round had not begun in 5000 ms` (or 5001), then `COULD_NOT_LOOK`.
- **Cut by a newer line:** `request R: the look's answer was cut before any of its words were sent` (only 07:17 had the
  switch that logs it).
- **No outcome logged:** none of the three.

## The figures

| | 9 Dec 07:17 | 8 Dec 19:01 |
|---|---|---|
| Look turns | 82 | 55 |
| Not begun in 5 s, ended with "I couldn't get a good look." | **12 of 82** | **0 of 55** |
| Began | 60 of 82 | 48 of 55 |
| Cut by a newer line before their first token | 10 of 82 | 0 of 55 |
| No outcome logged | 0 of 82 | 7 of 55 |
| First token on those begun: p50 | 2.18 s (n=60) | 1.83 s (n=48) |
| p90 | 3.90 s (n=60) | 2.46 s (n=48) |
| Max | 4.75 s (n=60) | 3.26 s (n=48) |

At 07:18:03 (request 2, journal lines 54 and 56): `chat request 147865 bytes, 5 messages, 57 tools; its answer began in
1747 ms`, then `request 2 look round had not begun in 5000 ms; the lamp says it could not look`: the answer's HTTP head
came in 1.7 s and its first event not in 5 s.

## What it shows and what it doesn't

- It shows 12 look turns on a slower morning ending at 5 s with "I couldn't get a good look." It does not show how
  many of those 12 would have begun by 12 s: their journals stop at 5 s.
- With the switch on, the look set's runs with every look switch on are in
  [look-train-lamp-6baf-20261209](../look-train-lamp-6baf-20261209/README.md). Owed still: a count of the looks
  answered past 5 s, the looks still ended at 12 s, and the holding line's time.

## What is left out, on purpose

What the lamp heard or said, the stills, the set's pictures and the rest of the journals: the rows hold request
numbers and milliseconds only.
