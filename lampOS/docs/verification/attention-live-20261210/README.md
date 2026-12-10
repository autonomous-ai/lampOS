# Attention switched on, live on lamp-6baf, 10 and 11 December 2026

The figures behind #10098 (the attention read on in the product's `lamp-eyes.service` and
`lamp-npu.service`, part of #9157): its two ROW posts, at 10 Dec 22:30 and 11 Dec 00:02 (GMT+7).
Every figure here comes with its count, and `python3 -I recompute.py` recomputes each one from the
files in this folder.

## What ran

**10 Dec, 22:30 to 22:57, the played set** (the ROW at 22:30):

- lamp-6baf, a quiet room. A display in front of the lamp showed the played set full screen, with
  sound from the Mac's speakers, from 22:31:35 for about 828 s. Nobody sat at the lamp.
- **The played set** ([steps.json](steps.json)) has 15 steps between two white flashes. The flashes
  map the media clock to the lamp's.
  - 8 steps of 72 s, `alone`: one person's close-up from a held-out AMI meeting, with that meeting's
    sound. The sound holds the person's own talk and the others'.
  - 7 steps of 30 s, `tv`: a silent listener's close-up while others talk.
- **The build:** lamp-eyes SHA-256 `9a9aed3fb89c…` and lamp-npu `43ec980eca97…`, the integration build
  of `88a2242c0d`.
  - `git diff f0935fe9c6 88a2242c0d` is one line of `docs/switches.md`, so the code is #10098's.
  - #10098's head `5d79b44742` is `f0935fe9c6` rebased, and `git range-diff` gives `=`.
- **The units:** #10098's lines ran as a development drop-in, `zz-attention.conf`, on lamp-eyes and
  lamp-npu. [session-start.txt](session-start.txt) has their start lines and the running environment.
  - The same switches as the units: `SPEAKING_HEARD`, `HEARD_ACTIVITY`, `SPEECH_OWN`, `SPAN`,
    `SPEAKING_ASD`, `ASD_MFCC=own`, `ASD_CARRY`, `ASD_LOOK_WAITS`, `CAMERA_READ_RT=21` with
    `LimitRTPRIO=21`, and `LAMP_EYES_NPU=on,mesh,print,asd` in both.
  - The differences: Silero VAD and Light-ASD's head were read from the build's folder, not
    `/opt/lampOS/eyes/models/`. The two `.nb` encoders were loaded by path, not from the Store. The
    eyes also had `--mouth-diagnostics on` and recorded each look, for the count.
  - The session file's `running env` line lists only `LAMP_EYES_(SPEAKING|SPEECH|HEARD|NPU|ASD)*`, so it
    does not show `CAMERA_READ_RT`. The run's header set `READ_RT=21`, which writes both lines into the
    drop-in; the header is in the run's log, off the repository.
- **The guard:** no unit restarted and lamp-update wrote no line during the run. The product's eyes,
  drop-ins, binary, environment and record folder were put back after.

**11 Dec, 00:02 to 00:12, the product paths** (the ROW at 00:02, [product-path-20261211/](product-path-20261211/)):

- #10098's own unit lines, as runtime drop-ins.
  [verify-main.txt](product-path-20261211/verify-main.txt) checks that their effect equals the units.
- The eyes' two models were where lamp-update puts them (#10097's entries). lamp-npu loaded Light-ASD's
  encoders by path, because the Store has none yet.
- 5 minutes of the talk clip, then a 90 s Store probe on #10098's exact lamp-npu line.

## How a second is scored (10 Dec)

The scorer is lamp-vision-evals' `score_monitor_build.py`; its hash is in
[source-sha256.txt](source-sha256.txt). [seconds.tsv](seconds.tsv) is its per-second table, counts only.

- **Seconds:** each step's seconds on its media clock, mapped to the lamp's clock, without each step's
  first 2 s (the face arriving after the black gap). That gives 8 × 70 + 7 × 28 = **756 seconds**.
- **Truth:** a second is `talk` when 13 or more of its 25 frame centres fall in the shown person's own
  talk. The talk comes from AMI's word timings, not from anyone's desk check. The tv steps' seconds are
  all silent.
  - `alone`: 228 talk seconds and 332 silent ones.
  - `tv`: 196 seconds.
- **A second counts** when a face is in half its looks or more. It is **yes** when 13/25 of its looks
  or more say `speaking: yes`. No second was left out this run.
- **The three rows:**
  - **Today's product rule (replay):** the run's recording through `lamp-eyes-replay` with the product
    unit's switches. Each look's own state.
  - **The switched-on build, live:** the lamp's own `humans/faces/tracked`, with the largest face's
    `speaking`, at the bus stamp.
  - **The same, at the looks' frames:** each bus message put on its own look by its bus sequence. The
    bus stamp lands a median 107 ms after the frame.

## The figures

Speaking, per second of the played set ([seconds.tsv](seconds.tsv); the scorer's whole output, with
the other rules it tried, is [scores.txt](scores.txt)):

| Row | Talk caught | Silent false | Others' talk false |
|---|---|---|---|
| Today's product rule (replay) | 108/228 (47.4%) | 39/332 (11.7%) | 17/196 (8.7%) |
| **Switched on, live** | **201/228 (88.2%)** | **23/332 (6.9%)** | **10/196 (5.1%)** |
| Switched on, at the looks' frames | 206/228 (90.4%) | 18/332 (5.4%) | 12/196 (6.1%) |

lamp-eyes' CPU, as a share of one core ([eyes-cpu.txt](eyes-cpu.txt), [cpu.txt](cpu.txt)):

- **How it is sampled:** lamp-eyes' utime + stime every 2 s.
  [clock-pairs.txt](clock-pairs.txt) puts each sample on the lamp's clock.
- **How a sample is placed:** in the step it falls in, from 2 s after the step's start to the step's
  end. A sample more than 1 s outside every step counts as "no face". Samples within 1 s of a step's
  edge are left out.

| What was on the display | Mean | p50 | p90 | Samples of 2 s |
|---|---|---|---|---|
| One person (`alone`) | 41.1% | 41.1% | 47.3% | 278 |
| A silent face, others talking (`tv`) | 43.2% | 43.2% | 47.3% | 98 |
| No face (black) | 16.5% | 17.2% | 19.9% | 14 |

From the journal ([journal-counters.txt](journal-counters.txt): only lamp-eyes' counter lines):

- **Looks on the NPU:** 2,544 of 2,548 (99.8%) in the 85 lines of 10 s each. 4 fell to the CPU: 3 were
  told busy and 1 hit the rate limit.
- **Light-ASD:** 767 seconds read in 14 minute lines.

The product paths, 11 Dec, main play
([journal-counters-main.txt](product-path-20261211/journal-counters-main.txt)):

- **Light-ASD:** 287 seconds read in 5 minute lines (49, 59, 60, 59, 60).
- **Looks on the NPU:** 887 of 887 in the 30 lines of 10 s each.
- **The Store probe:** the Store has no `asd_visual` or `asd_audio` yet, so lamp-npu retried every
  30 s. After 30 s the eyes gave `LAMP_EYES_SPEAKING_HEARD`'s reading
  ([row-10098-lines.txt](product-path-20261211/row-10098-lines.txt),
  [summary.txt](product-path-20261211/summary.txt)).

## What it can't say

- One played set, one lamp and one room. The people are on a display, not at the desk.
- Today's rule is a replay of the same recording. It was not run live.
- No measure of today's product CPU was taken on this played set. So this folder gives no before
  figure from the same sitting, only the switched-on build's own.
- The journal holds no line on whether the camera reads' real-time raise took (P3-3 on the HOLD).

## Off the repository

The recordings stay on the vision builder's Mac and are not committed:

- the camera's frames and Light-ASD's crops (pictures of people);
- the lamp's microphone;
- the bus, with what the voice heard (words);
- the journal's face lines.

They are in lamp-vision-evals `data/attention-live-20261209/monitor-quiet/run-20261210-223043/` and
`product-path-smoke/run-20261211-000210/`. Each original's SHA-256 is in
[source-sha256.txt](source-sha256.txt), and the files copied unchanged have the same hash here.

## Recompute

```
$ python3 -I recompute.py
speaking, 756 scored seconds of the played set (seconds.tsv)
row                                      talk caught      silent false   others talk false
today's product rule (replay)        108/228   47.4%    39/332   11.7%      17/196    8.7%
the switched-on build, live          201/228   88.2%    23/332    6.9%      10/196    5.1%
  the same, at the looks' frames     206/228   90.4%    18/332    5.4%      12/196    6.1%

lamp-eyes' CPU, % of a core, 421 samples every 2 s (eyes-cpu.txt)
alone    mean  41.1  p50  41.1  p90  47.3  n=278
tv       mean  43.2  p50  43.2  p90  47.3  n=98
no face  mean  16.5  p50  17.2  p90  19.9  n=14

10 Dec 22:30 run (journal-counters.txt):
  looks on the NPU in the 10 s lines: 2544 of 2548 (99.8%), 4 on the CPU
  Light-ASD: 767 seconds read in 14 minute lines

11 Dec 00:02 product paths, main play (product-path-20261211/journal-counters-main.txt):
  looks on the NPU in the 10 s lines: 887 of 887 (100.0%), 0 on the CPU
  Light-ASD: 287 seconds read in 5 minute lines
```
