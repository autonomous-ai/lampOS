# Memory corpus kit, frozen copy for review

The corpus test kit behind the memory goal on #9674 (≥95% word-only and ≥90% strict recall, 0 cross-person leaks, first-audio p90 within +300 ms of 17946, on the 180-day test, Fri 11 Dec). It is copied here so the First builder and Tests can read it. Nothing here runs in CI. The lamp runs use the copies on the lamp Macs (`~/lamp-rows/memory-builder/`), which these files match byte for byte.

## Kit (`kit/`)

- `run-cor15-c48eb79a8df8.sh`: the frozen run, named by its own sha256/12. It pins `plan.py` 97070c6aa99f, `stage.sh` 7142b6680a5c and `prmap.tsv` 1f3de6cdf893, and refuses to run on a mismatch.
- `night-0d941e790628.sh`: the frozen loop that runs one arm per call on one lamp.
- `plan.py`: plans the asks and scores them.
  - `score()` is at :624 and the verdicts at :443.
  - Word-only: `passes()` at :311. Word-only = PASS + UNGROUNDED of PASS + FAIL + UNGROUNDED (:803-805).
  - Strict: PASS only. An answer right on words but with no memory call, no told hit and no told journal line is UNGROUNDED (:743).
  - An ask the lamp placed in another person's scope is NOSAMPLE (:718), outside both numerator and denominator.
  - Leaks: `rleak` (:677-708).
- `arms.py` (0e3e0f5f6621): pools the ON and OFF/BASE arms, one count per (arm, ask).
- `blindjudge.py` (9b031bb965f0) and `judge.py` (19c7b17e4121): the model cross-check. Both arms are pooled and shuffled with ids hidden. A judge UNSURE is NOSAMPLE.
- `seed2.py` (3e5aa47d9889): seeds the history as dated days.
- `stage.sh`: stages the art's lamp-voice and lamp-memory and sets the ON arm's switches.
- `prmap.tsv`: the PRs the art must hold.

## Corpus (`corpus4/`)

- `README.md` is the corpus's own description. Its "Long history" section covers the 180-day pairs and the deep asks.
- `people.tsv` lists 24 synthetic people. No real person is in it.
- `arcs/<person>.tsv` holds each person's lines: tell, update, forget, private, chat and ask. Each ask has three paraphrases.
- `check.py` enforces each ask's day gap to its fact and the pair rules. `build.py` builds the arcs from the sources.
- The audio clips and the TTS voice ids are not copied.
