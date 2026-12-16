# Light-ASD's head batched, and the MFCCs' real FFT: the Mac, 15 December 2026

The host figures behind `docs/eyes.md`'s paragraphs on Light-ASD's head and
"The sound made here". Numbers only: no picture, crop or sound is kept here.
Not run on a lamp; the lamp check is lamp-vision-evals
`data/eyes-cpu-20261215/headmfcc/` (base build against branch build).

## What changed

- **The head** (`asd::Head::scores`). Each GRU's input projections are made
  for the second's 25 frames at once (`Gru::inputs`), each weight row read
  once for all of them, before the steps that need the state. Every sum
  (`dot`) runs in eight lanes, which the compiler keeps in vector registers,
  instead of one running sum that waits on each add. The lanes are written
  index by index: optimised, the same vector code as a zip of lanes;
  unoptimised (the tests' build), 2.4 times faster than the running sum,
  where a zip of zips was 3 times slower and made two timing tests late. A
  read allocates 11 buffers, not 256 (`tests/asd_head_alloc.rs`).
- **The MFCCs** (`asd::mfcc::Mfcc::power`). The window's 512-point FFT is
  made as a 256-point complex FFT of its sample pairs, then split: half the
  work of a 512-point complex FFT with its imaginary half zero. Each stage's
  twiddles sit in order, and the inputs are put at their bit-reversed places
  as they are read. An f32 version was tried first: it missed
  python_speech_features' own by 1.5e-5 on the fixture, over the test's
  1e-5, so it is f64.
- **The MFCCs' start line** ends "by a real-input FFT": the string only the
  branch's build holds, which the lamp kit greps for and checks the branch
  block says (DISK-RULES.md).

## Equivalence

| Check | Result | Where |
|---|---|---|
| The head against the step-by-step code it replaced: 12 made-up heads of 128, 25 frames each | every score within 1e-6; 3.7e-8 at most | `asd::tests::the_batched_head_matches_the_step_by_step_one` |
| The pinned fine-tune's head against PyTorch's 25 scores (`ASD_HEAD_CHECK`) | within 1e-5, as before | `asd::tests::the_real_head_scores_as_pytorch_does_when_its_files_are_given` |
| The tiny PyTorch head | within 1e-5 of PyTorch; within 1e-6 of the step-by-step code | `asd::tests` |
| The real FFT against the 512-point complex one: 200 made-up windows, quiet to full scale, and silence | each bin within 7.8e-16 of the window's largest; every f32 coefficient the same (0 f32 steps); silence exactly 0 | `asd::mfcc::tests::the_real_fft_keeps_the_f64_spectrum_and_coefficients` |
| python_speech_features' own MFCCs (the fixture) | within 1e-5, as before | `asd::mfcc::tests::the_frames_are_python_speech_features_own` |
| A recording's sound, base against branch: `material/run.wav` of 9 Dec's capture | 82,738 frames, 1,075,594 coefficients, **0 differ** | `mfcc-run-wav.txt` |
| `lamp-eyes-replay --asd` of 9 Dec's 25-a-second capture (640x480; frames, held boxes; MFCCs from `run.wav` by each build), base against branch | 771 seconds read on both; every score within 2e-6 (mean 3.2e-7); **0 verdicts changed**, 183 yes on both | `replay-capture-640x480.txt` |

The replay ran before the lanes were written index by index; the sums are
in the same order either way, so its scores stand. The timings below were
re-run on the final code.

Every check above is an equivalence check: it passes with either code. One
test fails without the change: `tests/asd_head_alloc.rs`. A read made 256
allocations on lamp-voice (the test said so), and the bar is 12.

## Cost on the Mac

`asd_sound_head time`, on the 10 Dec monitor run's `mic2.wav` and the pinned
head. The builds ran in turn, base then branch, twice (`timing.txt`). Each
was built in the branch worktree's own target (DISK-RULES.md). The host was
an M1 Max with a load of 167 to 188, so the ratio is the figure.

| | Base (median) | Branch (median) | Less |
|---|---|---|---|
| `Feed::block`, a 20 ms block (two frames) | 12.9, 11.8 us | 5.71, 5.75 us | about 52% |
| `Head::scores`, a read of 25 frames | 3.31, 3.41 ms | 1.36, 1.37 ms | about 59% |

On lamp-6baf the MFCCs took 215 to 224 us a block (14 Dec, the mfcc kit),
about 1.1 points of a core. The head was not timed there; at 4 to 7 times
the Mac's it is about 13 to 22 ms a read, or 1.0 to 1.8 points at about 0.8
reads a second. A single running sum per dot product also waits on each
add, which an in-order core feels more than the Mac, so the lamp's share
saved may be larger; the lamp check measures it.

## How it was run

From `lampOS/` of the branch's worktree, `CARGO_TARGET_DIR` its own
`target/`. (`lampOS/` and `-p lamp-eyes` were the workspace's and the
package's names before the 16 Dec restructure; they are `os/` and
`-p pai-eyes` now.) The base binaries were built first at lamp-voice `0470d59c71`
(the branch's source stashed), with the example alone added:

    cargo build --locked --release -p lamp-eyes --example asd_sound_head --bin lamp-eyes-replay
    asd_sound_head time MIC2_WAV HEAD_BIN                 # base, branch, base, branch
    asd_sound_head mfcc RUN_WAV 389271972259 DIR/mfcc.f32  # each build into its own DIR
    python3 -I ../eyes-decode-cost-20261211/pair_frames.py FRAMES25_BIN FACES_JSONL DIR/frames.bin
    lamp-eyes-replay --asd DIR --visual asd_visual_conv3d.onnx --audio asd_audio.onnx --head asd_head_f32.bin --out DIR/out
    python3 -I ../eyes-decode-cost-20261211/compare_scores.py BASE/out/scores.jsonl BRANCH/out/scores.jsonl

The recordings and models are in lamp-vision-evals on the builders' Mac
(`/Users/macbookpro/projects/autonomous-ai/lamp-vision-evals/data/`):

- `attention-live-monitor-20261209/capture/run-20261209-002341/`: its
  `attn-mon-1796750634453/frames25.bin`, `asd-in/faces.jsonl` and
  `asd-in/mfcc.f32`'s start;
- `attention-live-monitor-20261209/material/run.wav`;
- `attention-live-20261209/monitor-looksfirst-a/talk10-20261210-212629/attn-mon-1796912835954/mic2.wav`;
- the models under `attention-climb-20261208/asd-ft2-all/models/`.

The remade `frames.bin` and the replays' scores were deleted after their
numbers were taken. The scores' SHA-256 began `ea99024f7b22` (base) and
`32c595343ce7` (branch).
