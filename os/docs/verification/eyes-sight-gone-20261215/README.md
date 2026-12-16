# camera/jpeg from camera/image, the Mac, 15 December 2026

**The scaling these figures measured is not done: the path not taken (15 Dec).** The developer bridge's `camera/jpeg`
sends each `camera/image` frame as the camera made it, with no decode or encode (`dev/bridge/HANDOFF.md`, "The
camera"; #10152). #10547's lamp check on lamp-6baf measured lamp-control at 41.5% of a core halving each 1280x960
frame, against 7.0% passing the camera's frame through (`docs/verification/control-camera-topic-20261214/`): about
15 ms a frame, some 5 times the Mac's time. By that ratio the bridge's 1/4 decode and encode again would have cost
about 5 to 6 points of a lamp core at its 5 frames a second, an estimate, not measured on a lamp. So
`camera_topic::for_sending`, its libjpeg-turbo module and its bench were removed; the bench is
`lampOS/dev/bridge/examples/camera_quarter_bench.rs` at `66572539a6`. `quarter-bench.txt` stays as the Mac
measurement of the removed code.

These are numbers only. No picture, crop or frame is kept here, and none was viewed. Nothing here ran on a lamp.

The recordings are in `lamp-vision-evals/data/` on the builders' Mac (written `data/` below), not in git. They are
the two recordings lamp-control's halving was measured on (`docs/verification/control-camera-topic-20261214/`):
the camera's own 1280x960 MJPEG frames, 4:2:2.

## File

| File | What | Command (from `data/`'s parent, the example built `--release`) |
|---|---|---|
| `quarter-bench.txt` | The removed `lamp_bridge::camera_topic::for_sending` on every frame of two recordings: its time (best of 5) and the bytes it gave | `BEST=5 target/release/examples/camera_quarter_bench data/two-person-20261204/1796379548829/frames data/attention-live-20261209/monitor-looksfirst-a/talk10-20261210-212629/1796912826585/frames` |

The file starts with the time, the Mac and its load. The Mac was busy with other builds: load 70 to 112. The time is
one call, from the frame's bytes to the 320x240 JPEG: the decode at 1/4 in the DCT and the encode again. It leaves
out the file's read and the base64.

## The figures, each with its count

| Figure | Value | n / N |
|---|---|---|
| The camera's 1280x960 frames, as read (and, since the scaling went, as sent) | 135.9 and 104.3 kB mean (p95 154.6, 125.4) | 4,343 + 1,613 = 5,956 / 5,957 (one frame has no header) |
| Scaled to 320x240 (not sent) | 17.5 and 11.0 kB mean (p95 19.2, 14.9) | 5,956 / 5,957 |
| Time to scale one frame (best of 5) | p50 2.49 and 2.21 ms, mean 2.67 and 2.29, p95 3.21 and 3.13 | 5,956 / 5,957 |

At the bridge's most, 5 frames a second while a client subscribes, the scaling would have taken about 13 ms of one
M1 Max core a second. No lamp figure is measured here.
