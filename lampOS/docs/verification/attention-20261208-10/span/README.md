# HEARD_SPAN live, its union with the eyes' own spans, and the long line's last read: figures counted (9 and 10 Dec 2026, recounted 11 Dec)

`LAMP_EYES_SPEAKING_SPAN` and `LAMP_EYES_ASD_LONG_SPAN` (development only,
#9157). These are the figures that `eyes.md` ("HEARD_SPAN with the Light-ASD
veto", "A long line's last read") and the two `switches.md` rows give, each
with its counts. Offline only, on a Mac: never played on a lamp.

## The runs

All are the monitor stand-in: AMI's held-out meetings played on a monitor in
front of lamp-6baf. "Alone" steps are one person's talk with a silent room:
their talk seconds (caught or not) and their silent seconds (read speaking or
not). "TV" steps are others talking while the face is silent. Per second, the
first 2 s of each step left out.

- 9 Dec 00:24, quiet room (`attention-live-monitor-20261209/capture/run-20261209-002341`)
  and 9 Dec 12:30, noisy office (`attention-live-20261209/monitor-noisy/run-20261209-122952`):
  the lamp's microphone was not kept, so the played wav stands in for it,
  and Light-ASD read the played wav.
- 9 Dec 20:45, quiet room (`attention-live-20261209/monitor-quiet/run-20261209-204504`)
  and 10 Dec 06:20, quiet room (`monitor-quiet/run-20261210-062055`): the
  lamp's own microphone, and Light-ASD's reads of it landing 1 s after their
  second.

`attention-live-20261209/monitor-noisy/` holds six runs; the SPAN row's
figures are the 12:30 run's.

## The figures

"Same" means the recount gives exactly the docs' figure. **Changed** marks
the ones that do not. SHA-256: the first 12 hex digits; the full ones are
under Files.

| Figure in the docs | Recomputed (seconds) | File here | Original under lamp-vision-evals `data/` | SHA-256 |
|---|---|---|---|---|
| SPAN row: 72.4% of the person's talk caught, 1.8% silent false, 5.1% of TV false | Same: 165 of 228 / 6 of 332 / 10 of 196 (12:30; the voice's lines with the running-mean veto at -1.75, row `run V=-1.75`) | `monitor-noisy-122952-scores.txt` | `attention-live-20261209/monitor-noisy/run-20261209-122952/scores.txt` | `aeef57cf6fb1` |
| against 52.2 / 6.0 / 0.5 for LAMP_EYES_SPEAKING_ASD's own verdict live | Same: 119/228, 20/332, 1/196 (row `test build live (bus)`) | the same | the same | `aeef57cf6fb1` |
| The union with the eyes' spans, 9 Dec's quiet run, as `mirror_union.py` scores it: 87.3 / 8.0 / 6.6 with long-span | **Changed: 87.3 / 7.4 / 6.6**, 193/221, **24/324**, 12/183 | `mirror-union-recount.txt` | `attention-live-20261209/scripts/mirror_union.py` | `ff771788e659` |
| 90.0 / 8.0 / 6.6 without long-span | **Changed: 90.0 / 7.4 / 6.6**, 199/221, **24/324**, 12/183 | the same | the same | `ff771788e659` |
| LONG_SPAN, babble 10 dB under: silent seconds read speaking 88.9-90.1% without, 17.5-23.2% with | Same: 295-299 of 332 without, 58-77 of 332 with | `live-delay-fresh2.5.txt` | `attention-own-vad-20261209/causal/live-delay-fresh2.5.txt` | `7b7555cac607` |
| talk caught 82.5-87.7% (babble, with) | Same: 188-200 of 228 | the same | the same | `7b7555cac607` |
| "in the quiet room": talk caught 192-199 of 228 (195-200 without), silent false 4-6 of 332 (5-6 without) | Same numbers, but they are both runs (00:24 and 12:30) on the played wav with nothing mixed in, not a quiet room | the same | the same | `7b7555cac607` |
| livegap: the lamp caught 77-87% of the talk seconds on its own looks | Same: 171/221 (77.4%) on 9 Dec 20:45, 198/228 (86.8%) on 10 Dec 06:20: the lamp's own verdicts on its looks' frame times. As the live row scores them, 178/221 (80.5%) and 193/228 (84.6%) | `livegap-recount.txt` | `attention-next-20261210/scripts/livegap.py` | `0967c9a2cc22` |
| as the mirror with no voice line does (78.3% and 87.3%) | Same: 173/221, 199/228 | `livegap-recount.txt`, `union-fix-expected.txt` | `attention-next-20261210/cv/union-fix-expected.txt` | `816c3b86a723` |
| against 90.0% and 91.7% with it | Same: 199/221, 209/228 | `livegap.txt`, `livegap-recount.txt` | `attention-next-20261210/cv/livegap.txt` | `1f974c9facfe` |

**Why the union's 8.0 is now 7.4.** `mirror_union.py` keeps the voice's
speech parts as the lamp keeps them, each to its last `speaking` mark
(`lamp_parts.py`, its default since a review of 14856b1e60). 8.0% (26 of 324)
is with `LINE_PARTS=lines`, the own-VAD re-score's parts, each to the first
silent mark; that is also the re-score's own 87.3 / 8.0 / 6.6 (lamp-vision-evals
`attention-own-vad-20261209/joint-r7/`, `../own-speech/`). Both are in
`mirror-union-recount.txt`, with the two office runs.

**LONG_SPAN's spans are not the ones in force.** `live-delay-fresh2.5.txt`
used the second round's spans (on 0.3, off 0.05, 4 windows, 480 ms bridge,
32 ms before, 96 ms back) alone, without the voice's lines, reads landing
0.5, 1.0 or 1.5 s after their second and fresh for 2.5 s. With the spans in
force (0.98, 0.05, 2 windows, 640 ms, 96 ms, 0), the same script gives
(`live-delay-fresh2.5-in-force-recount.txt`):

- babble 10 dB under, silent seconds read speaking: 328-329 of 332
  (98.8-99.1%) without, 59-78 of 332 (17.8-23.5%) with; talk caught with,
  194-202 of 228 (85.1-88.6%);
- the played wav with nothing mixed in: talk caught 191-197 of 228 with
  (194-198 without), silent false 3-5 of 332 with (4-5 without).

## How it was recounted

- `mirror_union.py`, unchanged, on each run, with `LINE_PARTS=lamp` (its
  default) and `LINE_PARTS=lines`.
- `livegap_counts.py` imports `livegap.py`'s own `said`, `nx.py` and
  `livematch.py` unchanged and prints the counts behind each percentage,
  with `NEW_QUIET` set to the 06:20 run and its probabilities
  (`attention-next-20261210/probs/run-20261210-062055.mic2.silero-reset.npy`).
- `attention-own-vad-20261209/scripts/score_causal_live.py`, unchanged, with
  `FRESH_S=2.5`, lead 0 and delays 0.5, 1.0 and 1.5 s, on both runs, with an
  inputs file naming `causal/played.silero.npy` and
  `causal/room-babble10.silero.npy`. With the second round's spans it gives
  `live-delay-fresh2.5.txt` again, line for line; with the spans in force,
  the recount above.
- Each run through `guard_run.py`, so any write under lamp-vision-evals
  fails, with the scorer's Python (numpy, scipy), `python -I -B`, and
  `LAMP_VISION_EVALS` set to that checkout.
- `monitor-noisy-122952-scores.txt` is the run's `scores.txt` with the Mac's
  folders before `lamp-vision-evals/` cut from its first line; nothing else
  changed. The other copies are as they are.

## Off the repository

The played wav, the lamp's mic2 recordings, Silero's probabilities, the
frames and the bus recordings stay on the vision builder's Mac. Numbers only
here.

## Files

| File here | Original under lamp-vision-evals `data/` | Original's SHA-256 |
|---|---|---|
| `monitor-noisy-122952-scores.txt` | `attention-live-20261209/monitor-noisy/run-20261209-122952/scores.txt` (path cut) | `aeef57cf6fb198b7d6e1c20d95ad75c0c055685335cf2d5ba294f2a398d8890e` |
| `live-delay-fresh2.5.txt` | `attention-own-vad-20261209/causal/live-delay-fresh2.5.txt` | `7b7555cac6070d3fc9657968622651b5e987b757f8c627f652a6f6396d8195f6` |
| `livegap.txt` | `attention-next-20261210/cv/livegap.txt` | `1f974c9facfe8db188afdece2c52069dae8eb86534d41ecbbbd826c889e3ccaa` |
| `union-fix-expected.txt` | `attention-next-20261210/cv/union-fix-expected.txt` | `816c3b86a723a01b1ece7b41ce248dc08935034291314d32b63888502e500be6` |
| `mirror-union-recount.txt` | made here by `attention-live-20261209/scripts/mirror_union.py` | `ff771788e6597ff67e907d145f5ff888e8a92ecfb5c691c1cf1a001c6f2a751e` |
| `livegap-recount.txt` | made here by `livegap_counts.py` from `attention-next-20261210/scripts/livegap.py`, `nx.py`, `livematch.py` | `0967c9a2cc221527b9f109adff155b4f517fc5af6a40e1b5ba123e915fd553c3`, `19f6ba04af4d9899117cf00bac2a7ab80050634d0be5cc242b104fb5e26d4ccd`, `d62a6defce691ee9bc441a80c17f955d9cabd405eda63f368af41e13b9d9d13c` |
| `live-delay-fresh2.5-in-force-recount.txt` | made here by `attention-own-vad-20261209/scripts/score_causal_live.py` | `a975afce9f68ddaee9850399639e82be555c83466a170a3e43c2c52956c836a7` |
| `livegap_counts.py`, `guard_run.py` | written for this recount | — |

The lamp's parts come from `attention-live-20261209/scripts/lamp_parts.py`
(`3c597f2a830cbc62fb3169f0d087d04e1038c2b817874ecaa771ba96f69bb03c`); the veto
from `live_veto.py`
(`ff6e7b5dbba8128460a7cc6d1838c5ee168948685586b6ebb3adc4a4cf000967`).
