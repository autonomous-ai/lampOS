# Memory corpus kit, frozen copy for review

The corpus test kit behind the memory goal on #9674 (Fri 11 Dec; since 8 Dec it counts the owner's own asks on the 30-day test). It is copied here so the First builder and Tests can read it. Nothing here runs in CI. The lamp runs use the copies on the lamp Macs (`~/lamp-rows/memory-builder/`), which these files match byte for byte.

## Kit (`kit/`): cor16

`kit/` holds the cor16 freeze (8 Dec). It replaces the cor15 copy of commit 73166188e8; diff the two commits to see what changed. `kit/README.md` is the kit's own README as it sits beside the lamp copy (its header still reads kit-corpus15; cor16's changes are in the code comments marked `cor16`).

- `run-cor16-46cbb0445a27.sh`: the frozen run, named by its own sha256/12. It pins `plan.py` 237d3edff639, `stage.sh` ced8786a2fc8, `prmap.tsv` 9c5f6ba0429c, `seed2.py` 3e5aa47d9889 and `judge.py` 19c7b17e4121 (:325-331), and refuses to run on a mismatch.
- `night-7dff9120992a.sh`: the frozen loop that runs one arm per call on one lamp.
- `plan.py`: plans the asks and scores them.
  - Owner-only mode (the default, `CORPUS_OWNER=1`): one person, all asks theirs, no cross / long / deep ask (:177, :189).
  - Strict = word-right AND linked=y, and linked is per turn: the ask's ref id is in THIS request's told ids (journal + kept), or in the ids its own recall tool got; with no told-ids line, its lookup ids (:876-892). The older, session-wide link is printed beside as "oldlinked".
  - Goal 1 lines, per bucket (short, long, knowledge, recall other, TOTAL), word-only and strict: `owner_report` (:957-983).
  - The v2 leak, placement, hedged and no-answer-row rules (Sixth's READ-OK of 7 Dec) are unchanged from cor15.
- `arms.py` (e6772f80d9c7): pools the ON and BASE arms, one count per (arm, ask), and prints the owner buckets per arm.
- `blindjudge.py` (9b031bb965f0) and `judge.py` (19c7b17e4121): the model cross-check, unchanged.
- `seed2.py` (3e5aa47d9889): seeds the history as dated days, unchanged.
- `stage.sh`: stages the art's lamp-voice and lamp-memory and sets the ON arm's switches (art by `KIT_ART`, :100).
- `prmap.tsv`: the PRs the art must hold.

## Corpus (`corpus4/`)

- `README.md` is the corpus's own description. Its "Long history" section covers the 180-day pairs and the deep asks.
- `people.tsv` lists 24 synthetic people. No real person is in it.
- `arcs/<person>.tsv` holds each person's lines: tell, update, forget, private, chat and ask. Each ask has three paraphrases.
- `check.py` enforces each ask's day gap to its fact and the pair rules. `build.py` builds the arcs from the sources.
- The audio clips and the TTS voice ids are not copied.
