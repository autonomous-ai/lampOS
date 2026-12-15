# The fast camera stream from camera/image, the Mac, 14 December 2026

**The halving these figures measured is gone (15 Dec).** #10547's lamp check on lamp-6baf, at 24 frames a second,
measured lamp-control at 41.5% of a core halving each 1280x960 frame to 640x480, against 4.4% for the eyes' frames
socket and 7.0% passing the camera's frame through (lamp-vision-evals
`data/next-npu-topic-20261212/measure/controltopic-1215-0815-summary.txt`). So every size asked now gets the camera's
own frame, and `camera_topic::half` and its bench (`camera_half_bench.rs`, at `39c99ab3a3`) were removed. The files
below stay as the record of what the halving cost and gave on the Mac. `half-bench.txt`, and `replay.txt`'s 640x480
lines, are the removed code's.

The figures behind "The fast stream" in `docs/control.md` and #10547's body. These are numbers only. No picture,
crop or frame is kept here, and none was viewed. Nothing here ran on a lamp. The lamp check is the kit
`scripts/controltopic/run.sh` in lamp-vision-evals.

The recordings are in `lamp-vision-evals/data/` on the builders' Mac (written `data/` below), not in git. Every frame
with a header in the four recordings used is the camera's own MJPEG at libjpeg quality 77 (luma) and 66 (chroma) by
its tables, the same at 640x480 and 1280x960 (`quant-tables.txt`, 31,601 frames); its sampling is 4:2:2 (#10241's
`docs/verification/eyes-decode-cost-20261211/restart-intervals.txt`).

## Files

| File | What | Command (from `data/`'s parent, the examples built `--release`) |
|---|---|---|
| `frame-bytes.txt` | Each recording's frames by size: count, kB mean, p50, p95 | `python3 -I frame_bytes.py data/...` (headers only) |
| `half-bench.txt` | `camera_topic::half` on every 1280x960 frame of two recordings: its time (best of 5) and the bytes it gives | `BEST=5 target/release/examples/camera_half_bench data/... data/...` |
| `replay.txt` | The stream end to end: a stand-in for the eyes says each recorded frame on `camera/image` at 25 a second, as `lamp_eyes::camera_image` does, and one `Camera` stream takes them | `TMPDIR=/tmp target/release/examples/camera_topic_replay DIR SECONDS SIZE FPS` |
| `quant-tables.txt` | Each recording's frames by size and their quantisation tables' libjpeg quality | `python3 -I quant_tables.py data/...` (headers only) |
| `frame_bytes.py`, `quant_tables.py` | The scripts behind those two files | |

The two examples are `lampOS/crates/control/examples/camera_half_bench.rs` and `camera_topic_replay.rs`. Each file
starts with its command, the time and the Mac's load. The Mac was busy with other builds: load 6 to 33.

## The figures, each with its count

| Figure | Value | n / N | File |
|---|---|---|---|
| The camera's own 640x480 frames, 9 Dec, 25 a second (the frames socket's size, before) | 31.6 kB mean, p50 30.8, p95 41.9 | 20,692 / 20,692 | `frame-bytes.txt` (`frames25.bin`) |
| The camera's 1280x960 frames (the topic's, after; a `1280x720` stream gets these as they are) | 104.3, 135.9 and 135.2 kB mean in three recordings | 1,613 + 4,343 + 4,953 = 10,909 / 10,910 (one frame has no header) | `frame-bytes.txt` |
| 1280x960 halved to 640x480 (a `640x480` stream, after) | 32.0 and 50.4 kB mean (p95 40.8, 56.5) | 1,613 + 4,343 = 5,956 / 5,957 | `half-bench.txt` |
| Time to halve one frame (best of 5) | p50 3.27 and 2.81 ms, mean 3.51 and 2.85, p95 5.54 and 3.07 | 5,956 / 5,957 | `half-bench.txt` |
| Frames a second sent, `fps: 25` | 25.0 and 24.6 at 640x480, 25.0 at 1280x720, after the first 2 s | 497, 488, 498 frames in 20 s each | `replay.txt` |
| Bytes a frame sent | 37.8 and 47.6 kB mean at 640x480; 128.1 at 1280x720 (all 1280x960) | the same frames | `replay.txt` |
| `age_ms`, capture to send | 640x480: mean 4.4 and 5.7, p50 3, p95 11 and 13; 1280x720: 0 | the same frames | `replay.txt` |
| First frame after `on` | 33, 26 and 25 ms at `fps: 25`; 189 ms at `fps: 2` | 4 streams | `replay.txt` |
| The stream's CPU, % of one M1 Max core (with the stand-in eyes, less them alone, by `ps` over 20 s) | 11.5 and 12.3 at 640x480 `fps: 25`; 1.3 at 640x480 `fps: 2`; at 1280x720 within `ps`'s noise (−0.8) | 4 streams | `replay.txt` |

No lamp figure is measured here. An earlier run the same day, under a load of 30 to 60, gave 7.2 to 7.8% for the
stream's CPU. Its output was not kept, so that figure is not used.
