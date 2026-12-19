# Light-ASD only for a line: the Mac, 15 December 2026

These are the host figures behind "Only for a line" in `docs/eyes.md`
(`asd::Cropper::lazy`). Numbers only: no picture, crop or sound is kept here.
Run on lamp-9e5f on 16 December ("On the lamp", below); the lamp check is
lamp-vision-evals `data/eyes-cpu-20261215/asdlazy/` (base build against
branch build).

## What ran

On the builders' Mac (M1 Max, loaded at about 100 to 200 by other builds),
built in the worktree's own target:

    cargo build --locked --release -p pai-eyes --example asd_lazy_check
    target/release/examples/asd_lazy_check --lag-ms 272 capture FRAMES25_BIN FACES_JSONL
    target/release/examples/asd_lazy_check --lag-ms 272 looks DIR...
    (and again with --lag-ms 700)

`examples/asd_lazy_check.rs` runs two croppers side by side on the same
frames, each with the same made-up sound (each MFCC frame numbered, so every
second's differs):

- **As before:** `Cropper::new` decodes every frame and reads every due
  second.
- **Lazy:** `Cropper::lazy`, as the eyes' crop thread now does. It gets a
  seeded schedule of lines: gaps of 2 to 8 s, lines of 1 to 6 s, each found
  0 to `--lag-ms` after it began, as `Job::line` gives it.

Every second the lazy read hands the NPU is compared, byte for byte (its 25
crops and its 100 MFCC frames' bits), with the same face's same second read
as before. Two sets of seconds must be among them:

- **the seconds the looks' spans can use, by the schedule alone:** one ending
  after a line began and by its end, for a line found before it ended. SPAN's
  veto and CARRY read only those (`asd::Verdicts::running_mean`, `evidence`).
  This set does not use the lazy read's own rule;
- **the seconds the lazy rule wants:** those, and the tail kept after a line,
  up to `LINE_TAIL_US` after the newest frame offered with it, until the next
  line begins.

**The read as before is lamp-voice's own, byte for byte.** `askdigest.rs.txt`
is a scratch tool, not committed as code. It hashes every second
`Cropper::new` asks, in order, with the same made-up sound. Built against
lamp-voice's lamp-eyes (`0470d59c71`), it gave `lamp-voice-digests.txt`. The
branch's "as before" read gives the same eight digests (the last line of
each set in `lazy-check-lag272.txt`). So the rework of `Cropper::crop` (the
crops cut first, then the due seconds read, `Cropper::read`) changes no byte
of any second read.

**The recordings** are in `lamp-vision-evals` on the builders' Mac, under
`data/`, not in git:

- 9 Dec's 25-a-second capture (640 x 480, its looks' held boxes);
- the look frames of seven `--record on` sessions (1280 x 960, a look every
  third frame, the boxes held between, the frames 40 ms apart).

These are the sets of `verification/eyes-cpu-cut-20261214`.

**The lag:** `span-lag.txt`. The eyes' own speech detector found its spans
224 ms (p50) and at most 272 ms after they began, on three monitor runs'
`mic2.wav` (158 spans, through lamp-eyes' `own_speech_wav` example, the gate
and bursts of 4 as on the lamp). So `--lag-ms 272` is the measured worst case
for every line. `--lag-ms 700` is a stress run.

## Results, at the measured lag (`lazy-check-lag272.txt`)

| | 8 sets |
|---|---|
| Lines | 246; 803 s of 1,958 s (41%) on a line |
| Seconds read, as before / lazy | 1,740 / 912 |
| Seconds the looks' spans can use (the schedule alone) | 678: **0 missing** |
| Seconds the lazy rule wants | 912: **0 missing, 0 extra, 0 differ** |
| Decodes, as before / lazy | 43,362 / 28,130 (**35.1% fewer**); 15,131 frames never decoded |
| Seconds read late (due before their line was found) | 3 |
| Seconds let go (frames past the hold) | 0 |

The decodes saved are the time no line is heard, less each line's first
second's frames, which are decoded when it begins. With 41% of the time on a
line, 35% fewer decodes. With nobody talking, almost none are decoded. With
talk all the time, none are saved.

**A line's first read.** Two things can make it later than before (223 lines
with a first second):

- **frames later than before:** p50 0, p95 0, at most 2 frames (80 ms), in a
  line found after its first second was due;
- **the frames the step decodes:** when a line begins, its waiting frames
  are decoded, at most 29 in one step. On lamp-9e5f, at 1.27 ms a decode and
  crop (16 Dec, "On the lamp"), that is about 37 ms. In most lines the first second falls
  due after that step, so its own step decodes 1 frame, as before.

Together, at lamp-9e5f's 1.27 ms a decode (40 ms a frame, the step's one
frame included): p50 1 ms, p95 1 to 30 ms by set, at most 116 ms (one line
in 223: 2 frames later and 28 decoded). These are the same lines' frames
later and frames decoded as in the files here, which print them at
lamp-6baf's 1.87 ms (p50 2 ms, p95 2 to 45 ms, at most 132 ms). Measured on
the lamp ("On the lamp", the second run): the longest catch-up, from the
minute line's `the longest catch-up N frames in N ms`, took 20 frames in
60.3 ms, 3.0 ms a frame, about twice the 1.27 ms modelled. At that, the worst
line here (2 frames later, 28 decoded) would be about 165 ms. No reply waits for it. The voice reads who spoke a line from the
looks it already has at the line's end (`crates/voice`, `speaking_faces.rs`,
`speakers_with_boot`; `FOLLOW_DECIDED_WITHIN` waits for the known file, not
for Light-ASD). So a late first read can only move SPAN's veto to a later
look, at most one look (250 ms apart), in a few lines in a hundred.

**Short lines close together** (`lazy-check-short.txt`): gaps of 0.3 to 2 s, lines of 0.2 to 1.5 s, found up to
272 ms late, 1,028 lines, 49% of the time on a line.

- Of the 744 seconds the looks' spans can use, **0 were missing**.
- 0 extra, 0 differ, 0 let go. The read as before hashes the same as lamp-voice's.
- 33 of the rule's 1,530 seconds were not read. They are tail seconds after a line's end that a new line had begun
  after (the read keeps one line), and no look's span reads them.
- Lines this close keep almost every frame wanted: 0.3% fewer decodes.

**Stress, lines found up to 700 ms late** (`lazy-check-lag700.txt`, 2.6
times the measured worst):

- 5 of the 678 seconds the looks' spans can use were let go, their frames
  past the 1.5 s hold, each counted (`let go`) and not read short;
- 0 extra, 0 differ;
- 48 seconds read late;
- the first read up to 384 ms later.

## The tests that fail without it

In `asd::tests`:

- `with_no_line_the_lazy_read_decodes_no_frame_and_reads_no_second`;
- `a_line_reads_the_seconds_it_wants_byte_for_byte_as_if_every_frame_were_decoded`;
- `a_second_due_before_its_line_was_found_is_read_late_the_same_bytes`;
- `frames_wait_undecoded_no_longer_than_the_hold_and_go_at_a_clear`;
- `the_crop_thread_decodes_nothing_while_no_line_is_heard` (the threads, with
  `Job::line` `None`);
- `the_minute_line_counts_the_frames_and_seconds_no_line_read`;
- `a_clear_stops_a_lines_catch_up_so_no_frame_from_before_it_is_decoded`
  (the review's P3). Without the clear's check in the catch-up, 33 frames
  from before the clear were decoded after it;
- `a_line_found_after_the_hold_counts_every_second_it_wanted_as_let_go` (the
  review's P3). With unread seconds forgotten after 1.5 s, 2 of the 4 were
  counted;
- `short_lines_close_together_read_the_seconds_they_want_byte_for_byte`.

## Files

| File | What |
|---|---|
| `lazy-check-lag272.txt` | the check at the measured lag, one block a set |
| `lazy-check-lag700.txt` | the stress run |
| `lazy-check-short.txt` | short lines close together |
| `lamp-voice-digests.txt` | lamp-voice's own read hashed (`askdigest.rs.txt`) |
| `askdigest.rs.txt` | the scratch hashing tool (built against a lamp-eyes by path) |
| `span-lag.txt` | when the eyes' spans are found |

## On the lamp (16 December)

lamp-vision-evals `data/eyes-cpu-20261215/asdlazy/run.sh` on lamp-9e5f: main's
lamp-eyes at 7feece2914 (SHA-256 d2fcde21…) against this branch's, the same
arguments and environment, two pairs of 5-minute blocks with the muted face
clip on the right display. The run files are attached to #10784 as the
pre-release asset `lampos-rows-10784` (`lampos-rows-10784.zip`; numbers and
logs only). Below, `queue/` is the run's log and `measure/` the kit's files
per block: `-base-1.tsv` and so on (lamp-eyes' share of a core every 10 s,
30 samples a block), `-minutes.txt` (the journal's minute lines),
`-summary.txt` (each block and each build, then the bars). The logs' heading
`== lamp-6baf, read only` is the kit's old label: since 16 Dec its lamp.sh
reaches lamp-9e5f.

**How the CPU figures are made.** Each block's figure is the median of its
30 samples; "over all blocks" is the median of a build's 60 samples, both
blocks together, not the mean of the two blocks' medians. The kit's bar
(lower over all blocks and in each pair) was set on these medians before
the runs. The means of the same samples are lower on the branch in every
block too.

| | Run 1, 17:29 | Run 2, 18:36 |
|---|---|---|
| Branch build | a4a4ec31cc (b5efdd24…) | e6617b0493, the review's fixes (f648644b…) |
| Log | `queue/asdlazy-10784.log` | `queue/asdlazy2-10784.log` |
| Files | `measure/asdlazy-1216-1729-*` | `measure/asdlazy-1216-1836-*` |
| Over all blocks, median of 60 (`-summary.txt`, "all its blocks") | 36.5 to 32.9, **−3.6** | 30.1 to 24.7, **−5.4** |
| By pair, each block's median of 30 (`-summary.txt`, `base-1` … `branch-2`) | 36.1 to 31.4, 37.5 to 34.2 | 30.9 to 24.9, 29.4 to 24.6 |
| Mean of the two pairs' medians | 36.8 to 32.8, −4.0 | 30.2 to 24.8, −5.4 |
| Mean of the 60 samples (from the `.tsv` files) | 34.3 to 31.8, −2.5 | 28.4 to 24.2, −4.2 |
| Frames not decoded for no line (`-summary.txt`, branch) | 6,099 of 11,838 (52%) | 10,843 of 11,854 (91%) |
| Seconds read, base and branch | 460 and 167 | 460 and 26 |
| Seconds a line wanted and let go | 0 of 167 | 0 of 26 |
| Read late, undecoded, dropped, NPU fallbacks | 0, 0, 0, 0 | 0, 0, 0, 0 |
| A decode and crop | 1.27 ms on both | base 1.23 ms; branch 1.2 to 1.3 ms in each minute that decoded (`-minutes.txt`; the summary's 0.61 ms averages in the 5 minutes with no decode) |
| The longest catch-up (`-summary.txt`; the branch's `-minutes.txt`) | not in that build | 20 frames in 60.3 ms (branch-1); 21 in 46.5 ms (branch-2) |
| Verdict (`-summary.txt`) | PASS, 8 of 8 | PASS, 8 of 8 |

The saving grows as fewer lines are heard: in the quiet evening few lines
wanted seconds. Both runs restored lamp-eyes and lamp-npu as before
(`-after.txt` against `-before.txt`).
