# Looks first and its share on lamp-6baf, 10 Dec (#9157, #10117)

The evidence behind `LAMP_NPU_LOOKS_FIRST`'s lamp figures, in a place the readers can open: npu.md ("Looks
first"), switches.md and switches_vi.md (its row and section), and the comments in `crates/npu/src/looks_first.rs`.
Each figure there can be recounted from the line files here.

## What ran

- **The lamp:** lamp-6baf, its installed product with lamp-eyes and lamp-npu swapped for a test build by drop-ins,
  put back after each run. Each run's `*-run.txt` has the test build, the eyes' switches (`running env:`), lamp-npu's
  `LAMP_NPU_LOOKS_FIRST=on` start line and the restart guard's line.
- **The material:** the monitor stand-in of the vision evals: clips of the AMI meeting corpus on the display that
  lamp-6baf faces and from the Mac's speakers, with nobody at the desk. The 10-minute runs play `talk10`, one talking
  clip; the 23:28 run is the quiet monitor run (828 s: talk alone and a TV step).
- **Light-ASD's sound:** at 12:30, 12:45 and 21:26 the voice's MFCCs came from a development stand-in
  (`lamp-eyes-mfcc-standin`); at 23:28 the eyes made their own (`LAMP_EYES_ASD_MFCC=own`). Each `*-run.txt` says
  which.
- **The counts:** lamp-eyes' and lamp-npu's own journal lines, copied with their stamps; only the host name and the
  process id are left out of each line. Each
  `*-run.txt` also has the SHA-256 of every staged file.

## The runs

| Run | Build | Looks first | Share | `LAMP_EYES_ASD_LOOK_WAITS` | Files |
|---|---|---|---|---|---|
| 12:30, 10 min | lamp-eyes `b62df853`, lamp-npu `1334aee0`: the local integration `5f553fc1a0`, never pushed; its `crates/npu/src` is this pull request's `7a129b4d8e` | on | none yet | off | `1230-looks-first-alone-*` |
| 12:45, 10 min | the same, with the measurement build's fast reads (`LAMP_EYES_ASD_FAST_READS=on`, not in lamp-eyes here) | on | none yet | off | `1245-looks-first-alone-fast-reads-*` |
| 21:26, 10 min | lamp-eyes `a1c1f665`, lamp-npu `674d141e`: the local integration `ab69246570`, never pushed; its `crates/npu/src` is this pull request's `d9d049b283` and `scholes/npu-looks-first`'s `67f22465df` (before the deadline gate and the new count of shares used, `b138321c76`) | on | on | off | `2126-share-*` |
| 23:28, 14 min | lamp-eyes `8cf3b194`, lamp-npu `706e3aa2`: this pull request's `3de7667306`, clean; its `crates/npu` and `crates/eyes` are the same at `a80879530e` | on | on | on, as the product pairs them | `2328-share-look-waits-on-*` |

The builds are named by the first eight characters of each binary's SHA-256 (the `*-run.txt` lines give them whole).
Light-ASD's models were the pinned 14-meeting fine-tune in every run (`d453045d…` and `3dc7122c…`, as npu.md pins
them).

## The figures

| Run | Face looks on the NPU | All of a look's ops on the NPU | Light-ASD read | Shares (used) | Encoder runs that waited for the looks |
|---|---|---|---|---|---|
| 12:30 | 2,326 of 2,326 | 4,684 of 4,693 (the 9 others prints, at a bar) | 0 s in 10 min; lamp-npu told 566 asks `busy` | none | 350 of 566 |
| 12:45 | 2,334 of 2,334 | 4,752 of 4,765 (the 13 others prints, at a bar) | 0 s in 10 min; lamp-npu told 756 asks `busy` | none | 722 of 760 |
| 21:26 | 1,591 of 1,591 | 3,261 of 3,268, 99.79 % (the 7 others prints, at a bar) | 552 s in 10 min, 55.2 a minute; 7 refused, lamp-npu's 7 `busy` | 545 (544), the old count | 544 of 1,095, 270 ms in the mean |
| 23:28 | 2,322 of 2,322 | 4,622 of 4,639, 99.63 % (the 17 others prints: 16 at a bar, 1 as the NPU failed) | 754 s in 14 min, 53.9 a minute; 10 failed, lamp-npu's 10 `busy` | 748 (747), the new count | 751 of 1,505, 270 ms in the mean |

- **Looks held behind an encoder:** 0, 4, 0 and 2 of 4,640, 4,705, 3,234 and 4,585 look asks, at most 1 ms; none
  told `busy`.
- **The burst:** no look's `mesh` or `print` came past it in any minute line (0 in 10, 10, 10 and 14 lines). The lines
  give the longest gap each minute, not how many gaps they measured, so 120 ms is a chosen margin, not one sized from
  a count.
- **The board at 21:26:** at most 80.8 °C in its 121 `board/heat` reports, all `ok` (trip 90 °C, 100 °C in the one
  report from `cpub_idle_zone`;
  `2126-share-board-heat.txt`).
- **The old and new counts of shares used:** 21:26's lamp-npu counted a share used for any visual run within 640 ms
  of it; from `b138321c76` on, only the shared ask's own run ending within its window counts, as at 23:28.
- **23:28's refusals:** that build's Light-ASD minute line says reads failed at the NPU (`the NPU N`) and no
  refusals, so its summary's "0 refused" is not a count. Its 10 failures are lamp-npu's 10 encoder asks told `busy`.

## How to recount

- Face looks: the `LAMP_EYES_NPU=on, last 10 s` lines, `N looks by the NPU` and `N fell back to the CPU`.
- Mesh and print: the `=on,mesh, last minute` and `print=on, last minute` lines; a print's CPU count is the one
  `within PRINT_BORDER` of a bar plus the one `as the NPU failed`.
- Light-ASD: the `LAMP_EYES_SPEAKING_ASD, last minute` lines' `N seconds read`, `refused N more` and `the NPU N`.
- Looks first: lamp-npu's `LAMP_NPU_LOOKS_FIRST N looks' asks` minute lines, field by field.
- Each `*-summary.json` is the vision evals' summary of the same lines (`summarize_lf.py`), with the Mac's paths and
  the thermal zones left out; a recount of the line files gives the same numbers, except the 12:30 and 12:45
  summaries' `board_heat`, which no figure cites and no line file here holds.
- Light-ASD's refusals at 12:30 and 12:45: the docs give lamp-npu's count of encoder asks it told `busy` (566 and
  756, its minute lines); the eyes' own minute lines count 574 and 768 refused, over their own minutes.

## What is left out, on purpose

The frames and stills, the sound, the bus topics other than 21:26's `board/heat`, every other journal line, and every
path on the Mac. No line here names a person: the eyes' print lines count likenesses and name nobody.
