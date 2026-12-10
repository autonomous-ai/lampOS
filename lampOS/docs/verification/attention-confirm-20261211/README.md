# Attention's confirming run, lamp-6baf, 11 December 2026

A second run for #10147 (the HOLD points of train T-C, fixed). It used the same played set and the
same switches as #10098's run of 10 Dec at 22:30, on #10147's build. Every figure here comes with
its count, and `python3 -I recompute.py` recomputes each one from the files in this folder.

**The 22:30 run's folder** is `lampOS/docs/verification/attention-live-20261210/`. It is only on
#10098's branch, `scholes/attention-pr-switch-on`, not on this one:
[attention-live-20261210 at 1cc8e1a5f6](https://github.com/autonomous-ai/lampOS/tree/1cc8e1a5f61ba4d3ba8c40674105e48763a52911/lampOS/docs/verification/attention-live-20261210).
Its figures are quoted below beside this run's.

## What ran

**11 Dec, 05:47 to 06:06 GMT+7:**

- lamp-6baf, a quiet room. A display in front of the lamp showed the played set full screen, with
  sound from the Mac's speakers, from 05:48:38 for about 828 s. Nobody sat at the lamp.
- **The played set** is the same as 22:30's ([steps.json](steps.json)): 15 steps between two white
  flashes.
  - 8 steps of 72 s, `alone`: one person's close-up from a held-out AMI meeting.
  - 7 steps of 30 s, `tv`: a silent listener's close-up while others talk.
  - The truth columns of [seconds.tsv](seconds.tsv) equal 22:30's, second by second.
- **The build:** staged on the lamp in `/opt/lampOS/eyes/62397eb801e2…/`.
  - It was built in #10147's worktree at `1efec19d68`, at 05:14 to 05:16. That is before
    `d39cef9192`, #10147's head, was made at 05:22.
  - `d39cef9192` changes only the text of SPAN's start line in `crates/eyes/src/main.rs`. This run's
    line says "voice/activity is not read". With `LAMP_EYES_HEARD_ACTIVITY` on, the voice's marks come
    in through the eyes' own detector, and `d39cef9192` says so.
  - lamp-eyes' SHA-256 is `62397eb801e2…` ([session-start.txt](session-start.txt), `running:`).
  - lamp-npu ran from the same folder (`npu running:`). The SHA-256 of the build's copy staged there,
    `d9392e045d2b…`, is in [source-sha256.txt](source-sha256.txt). It was not read back on the lamp.
- **The units:** the same development drop-in, `zz-attention.conf`, on lamp-eyes and lamp-npu, with
  the same switches as 22:30.
  - The run's header is the same: `FAST=0 CARRY=1 MFCC=own DIAG=1 READ_RT=21 LONG_SPAN=0 LOOK_WAITS=1
    LOOKS_FIRST=0 ASD=1`.
  - The `running env` lines of the two session files differ only in the build's folder.
  - Two start lines' texts differ: SPAN's (above) and `ASD_CARRY`'s wording.
- **The guard:** no unit restarted and lamp-update wrote no line during the run. The product's eyes,
  drop-ins, binary, environment and record folder were put back after.

## What is scored, and what is not

**Only the two live rows are scored.** The replay rows aren't scored for this run: today's product
rule, and the offline rules beside it. This is why:

- The scoring's replay step failed, because the replay binary was missing from its build folder.
- The run's frames were deleted after that failed scoring.
- So the recording cannot be replayed now. For today's rule, 22:30's replay of the same played set
  is the comparison.

**The scorer** is lamp-vision-evals' `score_monitor_live_only.py`; its hash is in
[source-sha256.txt](source-sha256.txt). Its output is [scores-live-only.txt](scores-live-only.txt).

- It imports 22:30's scorer, `score_monitor_build.py`, and calls that scorer's own seconds, bus,
  per-second and tally functions.
- For "at the looks' frames" it takes each look's number, frame time and face from the recording's
  `looks.jsonl`, in place of the replay's `attention.jsonl`.
- **The check on 22:30's capture:**
  - its `looks.jsonl` equals the replay in number, frame time and face presence, for all 2,564 looks;
  - the wrapper gives back 22:30's live rows exactly: 201/228, 23/332, 10/196, and at the frames
    206/228, 18/332, 12/196.

**The scoring rules are 22:30's:**

- 756 seconds: each step's seconds without its first 2 s.
- Truth: `talk` when 13 or more of a second's 25 frame centres fall in the shown person's own talk,
  from AMI's word timings.
- A second counts when a face is in half its looks or more. It is yes when 13/25 of its looks or more
  say `speaking: yes`.
- No second was left out. 18 of the 2,564 looks had no bus message; at 22:30, 19 had none.

## The figures

Speaking, per second of the played set ([seconds.tsv](seconds.tsv)):

| Row | Talk caught | Silent false | Others' talk false |
|---|---|---|---|
| **This run, live** | **208/228 (91.2%)** | **23/332 (6.9%)** | **4/196 (2.0%)** |
| 22:30, live | 201/228 (88.2%) | 23/332 (6.9%) | 10/196 (5.1%) |
| This run, at the looks' frames | 210/228 (92.1%) | 21/332 (6.3%) | 4/196 (2.0%) |
| 22:30, at the looks' frames | 206/228 (90.4%) | 18/332 (5.4%) | 12/196 (6.1%) |
| 22:30, today's product rule (replay) | 108/228 (47.4%) | 39/332 (11.7%) | 17/196 (8.7%) |

There is one run of each build. This folder does not say whether the differences come from #10147's
fixes or from one run to the next.

lamp-eyes' CPU, as a share of one core ([eyes-cpu.txt](eyes-cpu.txt), [cpu.txt](cpu.txt)).
[clock-pairs.txt](clock-pairs.txt) puts each sample on the lamp's clock. Samples are placed as at
22:30:

- by their midpoint, in a step from 2 s after its start to its end;
- left out in a step's first 2 s or within 1 s of a step's start or end;
- "no face" more than 1 s outside every step.

The `alone` samples are also split by the scored seconds each one touches.

| What was on the display | This run: mean (samples of 2 s) | 22:30: mean (samples) |
|---|---|---|
| One person on screen (`alone`) | 41.4% (278) | 41.1% (278) |
| — inside talk seconds only | 43.5% (91) | 44.1% (92) |
| — inside silent seconds only | 40.2% (142) | 38.9% (141) |
| — across both | 40.8% (45) | 42.1% (45) |
| A silent face, others talking (`tv`) | 42.6% (97) | 43.2% (98) |
| No face (outside the steps) | 15.4% (14) | 16.5% (14) |

The 14 "no face" samples, on the media clock:

- 8 run from about 9 s before the media starts to 1 s before the first step, at 8.2 s. The start
  flash falls across two of them.
- 6 run from 1 s after the last step, at 822.2 s, to about 836 s. The first spans the end flash. The
  last 4 come after the media's end, at 827.4 s.

From the journal ([journal-counters.txt](journal-counters.txt), only lamp-eyes' counter lines):

- **Looks on the NPU:** 2,547 of 2,550 (99.9%) in the 85 lines of 10 s each. 3 fell to the CPU, each
  told busy. At 22:30 it was 2,544 of 2,548.
- **Light-ASD:** 767 seconds read in 14 minute lines, the same as at 22:30.

## What it can't say

- One run, one played set, one lamp and one room. The people are on a display, not at the desk.
- This run has no row for today's product rule, and the offline Light-ASD rows are not scored either.
- Whether the camera reads' real-time raise took is not shown.
- lamp-npu's hash is the staged copy's. It was not read back on the lamp.

## Off the repository

These stay on the vision builder's Mac and are not committed:

- the lamp's microphone;
- the bus, with what the voice heard (words);
- the journal's face lines;
- the looks file.

The frames are deleted. The rest is in lamp-vision-evals
`data/attention-live-20261209/monitor-quiet/run-20261211-054747/`.

- Each original's SHA-256 is in [source-sha256.txt](source-sha256.txt). The files copied unchanged
  have the same hash here.
- `scores-live-only.txt` differs from its original only in line 1: the Mac's absolute path is cut to
  start at `lamp-vision-evals/`.

## Recompute

```
$ python3 -I recompute.py
speaking, 756 scored seconds of the played set (seconds.tsv)
row                                      talk caught      silent false   others talk false
the build, live                      208/228   91.2%    23/332    6.9%       4/196    2.0%
  the same, at the looks' frames     210/228   92.1%    21/332    6.3%       4/196    2.0%

lamp-eyes' CPU, % of a core, 421 samples every 2 s (eyes-cpu.txt)
alone          mean  41.4  p50  41.3  p90  47.1  n=278
  in talk      mean  43.5  p50  43.3  p90  48.8  n=91
  in silent    mean  40.2  p50  40.8  p90  44.8  n=142
  across both  mean  40.8  p50  41.3  p90  45.7  n=45
tv             mean  42.6  p50  42.6  p90  47.2  n=97
no face        mean  15.4  p50  15.9  p90  17.9  n=14

journal-counters.txt:
  looks on the NPU in the 10 s lines: 2547 of 2550 (99.9%), 3 on the CPU
  Light-ASD: 767 seconds read in 14 minute lines
```
