# The eyes' own speech detector's figures, counted (9 and 10 Dec 2026, recounted 11 Dec)

`LAMP_EYES_SPEECH_OWN` (off unless set, #9157). These are the figures that
`eyes.md` ("The eyes' own speech detector as the line"), its `switches.md`
row and the top of `crates/eyes/src/own_speech.rs` give, each with its
counts. Offline only, on a Mac: never played on a lamp.

## Which sound each figure is from

- **The lamp's own microphone.** mic2 as lamp-6baf recorded it in three live
  monitor runs on 9 Dec: quiet room 20:45 (`monitor-quiet/run-20261209-204504`),
  noisy office 13:34 and loud office 15:14 (`monitor-noisy/run-20261209-133427`,
  `-151413`). Light-ASD's reads are of that microphone too, landing 1 s after
  their second. The held-out figures, "the spans alone", "the voice's lines
  alone", the hold, and the quiet room's false seconds by cause are all from
  it.
- **The played wav.** The monitor's own sound file, standing in for the
  microphone on 9 Dec's first two monitor runs, whose microphone was not
  kept: quiet 00:24 (`attention-live-monitor-20261209/capture/run-20261209-002341`)
  and noisy office 12:30 (`attention-live-20261209/monitor-noisy/run-20261209-122952`).
  Light-ASD read the played wav there too. The babble figure (the played wav
  through a simulated room, office babble mixed 10 dB under the talk) and the
  "talk itself as the lines" figure are from it.
- **The voice's lines against the played talk.** The 73-86% is how much of
  the played talk's time the lamp's own `voice/activity` lines covered on
  those two runs.

## How a second is counted

Per second, the first 2 s of each step left out. "Alone" steps are one
person's talk with a silent room: their talk seconds (caught or not) and
their silent seconds (read speaking or not). "TV" steps are others talking
while the face is silent. "Today's veto" is the Light-ASD running mean since
the line began under -1.75, and once a line is over 10 s old its last read
under -1.0. The spans in force are on 0.98, off 0.05, 2 windows, 640 ms
bridge, 96 ms before, ending with the last window (the quiet fold's, tuned
on the two offices).

## The figures

"Same" means the recount gives exactly the docs' figure. **Changed** marks
the ones that do not. SHA-256: the first 12 hex digits; the full ones are
under Files.

| Figure in the docs | Recomputed (seconds) | File here | Original under lamp-vision-evals `data/` | SHA-256 |
|---|---|---|---|---|
| Held out, quiet room, today's veto: 87.3% / 8.0% / 6.6% | Same: 193 of 221 / 26 of 324 / 12 of 183 | `held-out-r7.json` (first fold, `held_out_default_veto`), `held-out-r7-recount.txt` | `attention-own-vad-20261209/joint-r7/joint-cv.json` | `cd4c9a2931c0` |
| Noisy office 69.4 / 3.3 / 11.8 | Same: 154/222, 11/329, 22/187 | the same | the same | `cd4c9a2931c0` |
| Loud office 79.7 / 20.1 / 12.4 | Same: 177/222, 65/323, 22/178 | the same | the same | `cd4c9a2931c0` |
| Quiet, the veto tuned with the spans (-2.0, no long-span): 90.5 / 8.3 / 9.3 | Same: 200/221, 27/324, 17/183 | `held-out-r7.json` (`held_out`) | the same | `cd4c9a2931c0` |
| The spans alone before: 77.8 / 7.7 / 13.1 | Same: 172/221, 25/324, 24/183 | `before-r7-recount.txt` (`before-r7-cv.txt` has % only) | `attention-own-vad-20261209/lampmic-cv/cv.txt` | `8bfe0f2b9a11` |
| The voice's lines alone: 78.7 / 6.5 / 12.6 | Same: 174/221, 21/324, 23/183 | the same | the same | `8bfe0f2b9a11` |
| Without the hold the quiet room reads 8 more silent seconds speaking | **Changed: 6 more** against the numbers it follows: 32 of 324 without, 26 with (today's veto). The 8 is the fifth round's, before Silero was restarted after holds: 33 against 25 (veto -2.0), 32 against 24 (today's veto) | `hold-recount.txt`, `quiet-errors-round5.json`, `quiet-errors-round5-nohold.json` | `attention-own-vad-20261209/joint/why-quiet.json`, `why-quiet-nohold.json` | `8ef5a881ad33`, `9ac43a14212b` |
| The quiet room's remaining false seconds: talk edges (17 of 25) and short room sounds over before a read lands (5) | **Changed: 17 of 27 and 6** with the veto tuned with the spans (90.5 / 8.3 / 9.3, the figure the sentence follows); 17 of 26 and 6 with today's veto. 17 of 25 and 5 are the fifth round's (90.0 / 7.7 / 9.3) | `quiet-errors-r7.json`, `quiet-errors-r7-todays-veto.json`, `quiet-errors-round5.json` | `attention-own-vad-20261209/joint/why-quiet.json` (round 5; round 7 has no file, recounted here) | `8ef5a881ad33` |
| Office babble 10 dB under the talk: about 90% of alone silent seconds read speaking | Same for the second round's spans (0.3, 0.05, 4, 480 ms, 32 ms, 96 ms back): 298/332 (89.8%) quiet run, 295/332 (88.9%) noisy run. **Changed with the spans in force: 329/332 (99.1%) and 328/332 (98.8%)** | `babble-round2-quiet-002341.txt`, `babble-round2-noisy-122952.txt`, `babble-in-force-recount.txt` | `attention-own-vad-20261209/causal/quiet-002341.txt`, `noisy-122952.txt` | `c06f79412fa6`, `6fe953030267` |
| The voice's lines covered 73-86% of the played talk | Same: 172 of 235 s (73.2%) at 12:30, 201 of 235 s (85.6%) at 00:24, seconds of time | `oracle-and-lines-*.txt`, the rows "lines … cover" | `attention-own-vad-20261209/score-quiet-002341.txt`, `score-noisy-122952.txt` | `7773fda7cb64`, `8ae00e2ac00f` |
| The rule with the talk itself as its lines caught 94.7-96% (`own_speech.rs`), 95% (`eyes.md`) | **One figure: 95.0%, 433 of 456 talk seconds** (217/228 at 00:24, 216/228 at 12:30), silent false 1 of 664: HEARD_SPAN exact with the running-mean veto at -1.75. "94.7" is the 12:30 run alone; "96" is the rule without the veto (219/228 on each run, 96.1%) | `oracle-and-lines-*.txt`, the rows "oracle: the played talk as lines" | the same | `7773fda7cb64`, `8ae00e2ac00f` |
| CPU estimated under 1% of an A76 core from the Mac's 0.16% | Mac: 1.345 s of model time for 827.4 s of sound, 0.16%, 0.052 ms a 32 ms window. The lamp's is an estimate, unmeasured: × 85 / 20.5 is about 0.7% of an A76 core (× 290 / 20.5, 2.3% of an A55) | `rust-check.txt` | `attention-own-vad-20261209/rust-check.txt` | `6f5e2647ce9a` |

On the CPU line: 85 ms and 290 ms are Face Mesh V2 under tract on lamp-52e6's
A76 and A55, in lampOS `models/mouth/SOURCE.md`. The Mac's 20.5 ms for the
same model is only stated in lamp-vision-evals'
`data/attention-own-vad-20261209/README.md`; no file holds that measure.

The 73-86% covers 9 Dec's first two runs only. The later runs' own notes
give 62% (13:34), 81.7% (15:14) and 77.5% (20:45).

## How it was recounted

- **Copies:** as they are, except that the first line of
  `oracle-and-lines-*.txt` and `babble-round2-*.txt` names the capture
  folder, and the Mac's folders before `lamp-vision-evals/` were cut from it.
  Nothing else changed.
- **Recounts:** `own_counts.py` and `hold_counts.py` import lamp-vision-evals'
  `cv_tune.py` and `joint_veto.py` unchanged and print counts they already
  make. `guard_run.py` runs a script so that any write under lamp-vision-evals
  fails. With the scorer's Python (numpy, scipy), `LAMP_VISION_EVALS` set to
  that checkout:
  - `python -I -B guard_run.py own_counts.py r7 OUT` gives
    `held-out-r7-recount.txt` and the `quiet-errors-r7*.json` (Silero
    restarted after holds, as `joint-r7/`);
  - `OWN_PROBS=continuous python -I -B guard_run.py own_counts.py before OUT`
    gives `before-r7-recount.txt` (Silero never restarted, as the fourth
    round);
  - `python -I -B guard_run.py hold_counts.py`, then again with
    `OWN_PROBS=continuous`, gives `hold-recount.txt`.
- **Babble:** `attention-own-vad-20261209/scripts/score_causal.py`, unchanged,
  on both runs, with the spans in force and the probabilities in `causal/`
  (`played.silero.npy`, `room-babble10.silero.npy`). The same with the second
  round's spans gives `causal/*.txt`'s numbers again. The rows read are
  "causal, + ASD run -1.75": each look sees the spans as they stood when it
  asked. These are the eyes' spans alone, without the voice's lines, and
  Light-ASD read the played wav, which has no babble.

## Off the repository

The played wav, the lamp's mic2 recordings, Silero's probabilities, the
frames and the bus recordings stay on the vision builder's Mac. Numbers only
here.

## Files

| File here | Original under lamp-vision-evals `data/` | Original's SHA-256 |
|---|---|---|
| `held-out-r7.json` | `attention-own-vad-20261209/joint-r7/joint-cv.json` | `cd4c9a2931c0e98597739e7ad3a96d81f5bc20d9f16a3e1d48b32a43b8a00fc6` |
| `held-out-r7-cv.txt` (the log, renamed: `*.log` is not committed) | `attention-own-vad-20261209/joint-r7/cv.log` | `c3c7cead8617a2ef63a70dde6558184b2cf943d420859e55d3dd50b3b7b35046` |
| `before-r7-cv.txt` | `attention-own-vad-20261209/lampmic-cv/cv.txt` | `8bfe0f2b9a11e7ab3ff7224714b4fdc991318b52dd0973787ac4823fd8128cb1` |
| `quiet-errors-round5.json` | `attention-own-vad-20261209/joint/why-quiet.json` | `8ef5a881ad33e44720fca7fc123ab7dedd7afb4d0b495caf7a068c25f3af1c05` |
| `quiet-errors-round5-nohold.json` | `attention-own-vad-20261209/joint/why-quiet-nohold.json` | `9ac43a14212b07ed0e0bc487a66a99aeca76f90dcd7d15fe6bb7bb6c5388d1dd` |
| `oracle-and-lines-quiet-002341.txt` | `attention-own-vad-20261209/score-quiet-002341.txt` (path cut) | `7773fda7cb64820650427d0c28febb6e3db10c0721eae3c2ea533d6934974c82` |
| `oracle-and-lines-noisy-122952.txt` | `attention-own-vad-20261209/score-noisy-122952.txt` (path cut) | `8ae00e2ac00f724882033040bf5987282c6a663f7a3a47fced0c52d0b487c6ba` |
| `babble-round2-quiet-002341.txt` | `attention-own-vad-20261209/causal/quiet-002341.txt` (path cut) | `c06f79412fa61e83abb55d5e6ff5c247376f66b59ba47d97b4b2f7818cd75910` |
| `babble-round2-noisy-122952.txt` | `attention-own-vad-20261209/causal/noisy-122952.txt` (path cut) | `6fe953030267a36ecfb8afa2ef096d342d0638612f75298f74f4d4550435d85c` |
| `rust-check.txt` | `attention-own-vad-20261209/rust-check.txt` | `6f5e2647ce9a73805eb71545692839400708b7d7a0e1887afe62cd551a56239e` |
| `held-out-r7-recount.txt`, `quiet-errors-r7.json`, `quiet-errors-r7-todays-veto.json`, `before-r7-recount.txt`, `hold-recount.txt` | made here by `own_counts.py` and `hold_counts.py` from `attention-own-vad-20261209/scripts/cv_tune.py` and `joint_veto.py` | `4272a1bfe1eb1aa0cd5dcce1ab2a36002141dd50e798648be812b4f0a09e05ab`, `c466f5a6535aa5dd072fdc85ed88b0951f23708865bf1f50189b5e75faa79347` |
| `babble-in-force-recount.txt` | made here by `attention-own-vad-20261209/scripts/score_causal.py` from `causal/room-babble10.silero.npy` and `causal/played.silero.npy` | `026111fe6a6287b547b5c14b53d3014776ea120943236f950c8ffe7502bfc7a2`, `cc0ec12aad586982c612cf1417ec7226d1eb50904c8a0a87eeadcc80de43702b`, `9f404d7dc03a567a953b26c7a6100941079d5f44127c8252d23ffd1e9c64f7e8` |
| `own_counts.py`, `hold_counts.py`, `guard_run.py` | written for this recount | — |

The Silero probabilities the recounts read (not copied): quiet 20:45
`attention-own-vad-20261209/lampmic-cv/reset/run-20261209-204504.mic2.silero-reset.npy`
(`81fe01dad1e0edc38a257eb6720672cbff960a5f27ce6412f8027758f2061c93`) and, never
restarted, `attention-live-20261209/monitor-quiet/run-20261209-204504/own-causal/mic2.silero.npy`
(`c51a3cc1292cd35c9c36db9065a75618abeece7e8180305c69961989d861a25c`).
