# Hill-climbing the lamp's experience (first builder, 30 Nov 2026)

> The run instructions below describe the earlier `lamp-voice` unit. The current voice unit is `pai-voice.service`.

One change at a time, the same scene kit both ways, the winner kept.

1. **Pick the weakest row** of the latest results table (`results/*.txt`), e.g. interruptions, or unprompted
   answers to room talk.
2. **One change behind a switch** that targets it: a rule, a threshold, Jev's weight, a prompt. Nothing else moves.
3. **Arm A (off), then arm B (on)**, same lamp, same night, same Mac volume, same wake model:
   ```
   ./run.sh --label A-<change> --switches "<SWITCH>=off" --installed-wake
   # stage the switch on the lamp (a /run drop-in for the one unit), restart only that unit
   ./run.sh --label B-<change> --switches "<SWITCH>=on" --installed-wake
   ```
4. **Real use, both arms** where the change touches daily life: `./run.sh --real-use <hours>` over a comparable
   stretch with the switch off and on. These are the implicit rows: cut-ins, stops, pull-aways, false starts,
   repeats, engagement.
5. **Keep it** if its row improves and no one-person row (A, B, C, latency) gets worse beyond noise (one call in 20,
   or 0.2 s p50). **Drop it** otherwise. Write one line in `results/hillclimb-log.md`: date, change, A → B on the
   target row, the one-person rows, kept or dropped.
6. A kept change goes to its PR with both result files' numbers. A trade-off, where one row is better and another
   worse, goes to the product owner with both numbers.

Notes:
- `--installed-wake` pauses lamp-dbda's heylamp-4 trial for the run, because played TTS doesn't wake heylamp-4. Use it
  on both arms, or neither.
- At night `run.py` binds a daytime zone over lamp-voice's `/etc/localtime` for the run, so the scene's reminder is
  spoken (the lead's 15 Nov ruling: quiet hours must not stop tests). `restore.sh` removes it.
- Room questions (scene E) show answered or held. Whether the answer was right needs a person to listen, because the
  lamp doesn't log answer words, and we don't copy them.

## From 1 Dec 07:3x: the current loop is the baseline, and the new loop climbs until it beats it 100x (the product owner)

**The score: bad moments per hour of use.** Lower is better. Each one counts once:
- a call not answered;
- a question answered wrong (judged against the scene's truth);
- an answer whose first sound comes more than 5.0 s after the question ends, counted once (#9784, 8 Dec; the
  seconds past 1.5 s are reported apart, outside the score);
- the lamp speaking over a person;
- an unprompted answer to room talk;
- a reminder said over talk, or more than 10 s after a pause;
- a false wake;
- a repeat the person had to make.

**The target:** baseline ÷ new ≥ 100. Report the ratio every night, with each row's numbers beside it.

- **The baseline** is the current loop: the shipped build with its product switches, no overrides. It's re-measured in every session, because voices, network and model drift.
- **The new loop** is the current best configuration of the new architecture. Every change is one switch or one setting, measured against the new loop as it stood the session before. It's kept only if the score improves and no one-person row gets worse beyond noise.
- **The sessions** run on lamp-dbda in quiet hours, interleaved: baseline, new, baseline, new, in blocks, so drift cancels. Answers are judged by recording the lamp's own speech on the Mac's microphone at night with nobody in the room, transcribing it locally, and scoring it against the scene's truth. Nothing of a person is ever recorded.
