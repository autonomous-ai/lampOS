# Light-ASD's decode cut to the faces' rows, the Mac, 11 December 2026

The figures behind "Each frame cut to its faces' rows" in `docs/eyes.md`.
Numbers only: no picture, crop or sound is kept here. The lamp check (lamp-6baf, 14 Dec) is in `docs/eyes.md`: a decode and crop took the same time there, and lamp-eyes used 0.9 points of a core less.

History: measured on 11 Dec at #10241's first heads, when the cut was behind
a switch, `LAMP_EYES_ASD_ROWS` (`on`, the cut kept now; `tight`, a smaller
inexact region, dropped). On 13 Dec the switch went: the eyes always cut as
`on` did, and a frame that can't be cut is decoded whole-width. "Now" and
"off" below are that whole-width decode. The bench was re-run on 13 Dec at
the new code (last section).

The recordings are in `lamp-vision-evals` on the builders' Mac
(`/Users/macbookpro/projects/autonomous-ai/lamp-vision-evals/data/`, below
`data/`), not in git.

## The camera's restart intervals

`restart_intervals.py` reads each JPEG's header up to its scan
(`restart-intervals.txt`; its colours added after #10241's review, 13 Dec):

| Frames | Where (`data/`) | Size | DRI |
|---|---|---|---|
| 24,958 | the look frames of `two-person-20261204/1796379548829`, `exam-20261203/1796293839836`, `solo-20261202/1796205543281`, `live-fix-20261204/1796357961144`, `dryrun/1796182448905`, `attention-live-20261209/monitor-looksfirst-a/talk10-20261210-212629/1796912826585` and 12 of `attention-live-monitor-20261209/capture/run-20261209-002341/1796750629610` | 1280 x 960, 4:2:2 | 80: one MCU row |
| 3,291 | the rest of `.../run-20261209-002341/1796750629610` | 640 x 480, 4:2:2 | 40: one MCU row |
| 20,692 | `.../run-20261209-002341/attn-mon-1796750634453/frames25.bin`, 9 Dec's capture at 25 a second | 640 x 480, 4:2:2 | 40 |
| 3 | one each in `two-person`, `live-fix` and `dryrun` | no frame header: broken frames, which the cut refuses ("not a JPEG") and the eyes decode as before | — |

Two of them were taken at 25 a second, the rate the camera always runs at
since #10152 (12 Dec): 10 Dec's monitor run, with Light-ASD on (its
`run.log` start line: "the camera at 25 a second"), 1,613 frames at
1280 x 960 with `DRI` 80, and 9 Dec's `frames25.bin`, 20,692 at 640 x 480
with `DRI` 40. The one rate changes no interval.

Every frame with a header is YCbCr as libjpeg-turbo reads it, with neither a
JFIF nor an Adobe marker: by its component IDs, 1, 2, 3. Y is sampled the
finest (2 x 1, each colour 1 x 1). The cut is byte-exact only for such a
frame or a grey one, and `asd::rows::layout` refuses any other since the
review (an RGB frame's grey is made from G and B, upsampled from the rows
around each), so every recorded frame is still cut and the figures below
stand.

## 1280 x 960: the look frames

`cargo run --release -p lamp-eyes --example asd_rows_bench -- looks DIR` on
each of the five recordings with a near face (`looks-1280x960.txt`): each
look frame with a face 0.10 of the picture tall (the two largest), decoded as
now (`asd::decode_for_faces`), with `on` and with `tight`
(`asd::decode_rows_for_faces`), each way's best of 5, the three in turn. M1
Max, busy with other builds (load 10 to 46).

| Recording | Frames | Now (ms) | `on` | `tight` |
|---|---|---|---|---|
| two-person, 4 Dec | 4,046 | 1.037 | 0.856 (17.4% less) | 0.626 (39.6% less) |
| exam, 3 Dec | 5,160 | 1.081 | 0.899 (16.8%) | 0.635 (41.2%) |
| solo, 2 Dec | 4,353 | 1.029 | 0.812 (21.1%) | 0.570 (44.6%) |
| live-fix, 4 Dec | 4,227 | 0.961 | 0.753 (21.6%) | 0.537 (44.2%) |
| 10 Dec's monitor run (the face lower in the picture) | 1,560 | 1.176 | 0.693 (41.1%) | 0.486 (58.7%) |

With `on`, all 19,346 frames were cut and each region decoded was the same
bytes as now's; every crop at its look's box (20,220) was the same, with `on`
and with `tight`.

## 640 x 480: 9 Dec's capture at 25 a second

`pair_frames.py` remakes the capture's `asd-in/frames.bin` (deleted after the
run) from `frames25.bin` and `asd-in/faces.jsonl`. Then `lamp-eyes-replay --asd
DIR --visual asd_visual_conv3d.onnx --audio asd_audio.onnx --head
head/asd_head_f32.bin --rows off|on|tight`, the models from
`data/attention-climb-20261208/asd-ft2-all/models/` (the head pinned now,
`asd::HEAD_SHA256`), the three at once; `asd_rows_bench crops DIR on|tight`,
which runs two croppers side by side and compares every crop of every second
read; `compare_scores.py` on the replays' `scores.jsonl`
(`capture-640x480.txt`):

| | Decode a frame with a face (ms) | Crops changed of 19,275 | Seconds' scores changed of 771 | Verdicts changed |
|---|---|---|---|---|
| now | 0.46 | — | — | — |
| `on` | 0.28 (39% less) | 0 | 0 (`scores.jsonl` byte for byte) | 0 |
| `tight` | 0.21 (54% less) | 3 (2,289 pixels, largest difference 94, mean over all crops 0.00009) | 3 (by 0.0035 at most) | 0 |

`READ_MARGIN` set to 0.5 and to 1.0 instead of 0.75 and the same crop
comparison run: 10 crops changed with 0.5, none with 1.0.

## 13 Dec: re-run with no switch

`asd_rows_bench` adapted to the two ways left, whole-width
(`asd::decode_for_faces`) and cut to the rows (`asd::decode_rows_for_faces`,
the cut zeroed after each as the crop thread does), on the same recordings
(`rerun-20261213.txt`; M1 Max, load about 25 to 40):

| Recording | Frames | Whole-width (ms) | Cut to the rows |
|---|---|---|---|
| two-person, 4 Dec | 4,046 | 0.984 | 0.818 (16.9% less) |
| exam, 3 Dec | 5,160 | 1.021 | 0.849 (16.9%) |
| solo, 2 Dec | 4,353 | 1.033 | 0.813 (21.3%) |
| live-fix, 4 Dec | 4,227 | 0.982 | 0.773 (21.3%) |
| 10 Dec's monitor run | 1,560 | 1.327 | 0.777 (41.4%) |

All 19,346 frames were cut, each region the same bytes; every crop at its
look's box (20,220) the same. `asd_rows_bench crops` on 9 Dec's capture:
19,275 crops of 771 seconds read, none different.

## Files

- `restart_intervals.py`, `restart-intervals.txt`: the camera's restart
  intervals and colours.
- `looks-1280x960.txt`: `asd_rows_bench looks`, one line a recording.
- `rerun-20261213.txt`: the 13 Dec re-run, both modes.
- `pair_frames.py`, `compare_scores.py`, `capture-640x480.txt`: the 640 x 480
  capture's replays and crop comparison.
- The bench: `crates/eyes/examples/asd_rows_bench.rs`.
