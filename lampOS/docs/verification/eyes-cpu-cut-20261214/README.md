# Light-ASD decoded at the crop, in its crops' rows: the Mac, 14 December 2026

The host figures behind "The frame" and "Only the rows the crops read" in
`docs/eyes.md` (#10543). Numbers only: no picture, crop or sound is kept
here. Not run on a lamp.

## What ran

At `dde7cf56d6` (scholes/eyes-cpu-cut, stacked on #10241's `6f4cc8f8f6`;
the commit that adds this folder changes docs only), on the builders' Mac
(M1 Max, busy with other builds: load 52 at the start), from `lampOS/`:

    cargo build --locked --release -p lamp-eyes --example asd_rows_read_check
    target/release/examples/asd_rows_read_check capture FRAMES25_BIN FACES_JSONL > capture-640x480.txt
    target/release/examples/asd_rows_read_check looks DIR... > looks.txt

The example (`crates/eyes/examples/asd_rows_read_check.rs`) runs two Light-ASD
croppers side by side on the same frames:

- **"as it comes":** lamp-voice's way. `asd::decode_for_faces` decodes the
  faces' whole region as each frame comes, then `Cropper::frame` crops it.
- **"at its crop":** this branch's way. `Cropper::frame_jpeg` keeps each frame
  and decodes it at its crop, only in its crops' rows, first cut at its restart
  markers.

After every frame it compares each face's newest crop, byte for byte. Each crop
is the newest right after its own frame, so every crop is compared once. It
also times each way's decode on each frame, the two in turn, and reads the
cropper's counts.

The recordings are in `lamp-vision-evals` on the builders' Mac
(`/Users/macbookpro/projects/autonomous-ai/lamp-vision-evals/data/`, written
`data/` in the outputs), not in git:

- `capture`: 9 Dec's 25-a-second capture, 640 x 480. The frames are
  `data/attention-live-monitor-20261209/capture/run-20261209-002341/attn-mon-1796750634453/frames25.bin`,
  and the looks' boxes, held between looks, are `.../asd-in/faces.jsonl`.
- `looks`: the look frames of seven `--record on` sessions, 1280 x 960 (the
  last mostly 640 x 480). Each frame is a look's `frames/*.jpg`, its near
  faces from `looks.jsonl`, with a look every third frame and the boxes held
  between, the frames 40 ms apart. The sessions: `two-person-20261204`,
  `exam-20261203`, `solo-20261202`, `live-fix-20261204`, `dryrun`,
  `attention-live-20261209/monitor-looksfirst-a/talk10-20261210-212629`
  and `attention-live-monitor-20261209/capture/run-20261209-002341/1796750629610`.

## Results (`capture-640x480.txt`, `looks.txt`)

| Frames | With a face | Crops compared | Differ | ms as it comes | ms at its crop | Less |
|---|---|---|---|---|---|---|
| 9 Dec capture, 640 x 480 | 19,455 | 19,450 | 0 | 0.451 | 0.107 | 76% |
| two-person | 4,017 | 6,165 | 0 | 1.214 | 0.454 | 63% |
| exam | 5,164 | 5,389 | 0 | 1.044 | 0.320 | 69% |
| solo | 4,361 | 4,683 | 0 | 1.046 | 0.304 | 71% |
| live-fix | 4,224 | 4,463 | 0 | 0.995 | 0.295 | 70% |
| dry run | 1,520 | 1,592 | 0 | 0.966 | 0.280 | 71% |
| 10 Dec monitor run | 1,560 | 1,555 | 0 | 1.216 | 0.275 | 77% |
| 9 Dec looks | 3,102 | 3,150 | 0 | 0.377 | 0.092 | 76% |
| **All** | **43,403** | **46,447** | **0** | | | **63% to 77%** |

The "ms" columns are a frame's decode time, the mean over the frames with a
face.

- **Crops:** 46,447 of 46,447 are the same bytes.
- **Decodes at a crop:** 43,362. Of these, 43,359 were cut at the restart
  markers to the crops' rows and 3 were decoded whole-width ("a scan without
  its end", one each in exam, live-fix and the dry run). None fell back to the
  faces' whole region.
- **Broken frame:** one frame with no header (live-fix, "not a JPEG") was
  decoded as it came, failed both decoders, and was counted undecoded, as
  lamp-voice would.
- **Header read:** reading a frame's header as it comes took 1 to 6 µs a frame
  (0.001 to 0.006 ms).

The Mac was busy, so each way's absolute time moves with the load. The ratio,
both ways timed on the same frame in turn, is the figure. The lamp's own figure
is its lamp check.
