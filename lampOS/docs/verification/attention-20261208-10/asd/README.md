# Light-ASD's development figures, counted (8 and 9 Dec 2026, recounted 11 Dec)

`LAMP_EYES_SPEAKING_ASD` (off unless set, #9157, #9827). These are the
figures that `eyes.md`, `switches.md`, `npu.md` and `asd::ASD_BAR` give,
each with its counts. Offline only, on a Mac: never played on a lamp.

The held-out meetings are AMI's IS1009a and ES2004a, four close-ups each
(A to D). Nothing was re-run for this folder: the replays' saved reads were
scored again by the same scripts, and every figure came out as the docs give
it.

## How each is counted

- **Per second** (`asd_sec_eval.py`): a second is one of the replay's 1-s
  reads. It is speaking when at least 13 of its 25 frames are in the
  person's talk. It reads speaking when at least 13 of its frames score over
  the bar. Only seconds with the person at their place count. "While a line
  is heard" (gated): a second is read only while a line is open at its end,
  AMI's annotated speech of everyone standing in for the voice's lines.
  IS1009a has 655 speaking and 2,535 silent seconds; ES2004a 716 and 3,334.
- **2-s stretches** (`asd_ft_eval.py`, `asd_eval.py`, W 1 s): a look, 4 a
  second, says yes when the mean of the last second's frame scores is over
  the bar, only while a line is heard. A talk stretch is caught if any look
  from its start to 1 s after its end says yes. A silent stretch, at least
  1 s from any talk or vocal sound of the person, is false if any look in it
  does. Seated stretches only. IS1009a has 287 talk and 1,041 silent
  stretches (801 of them overlap someone else's heard speech: "listener");
  ES2004a 310 and 1,398 (1,052).
- **Validation** (`asd_sec_bars.py`): the last 20% of each training
  recording, 10,658 one-second windows (2,055 speaking). The bar is the one
  with the most speaking windows caught at 2% or fewer silent ones false.

## The figures

"Same" means the recount gives exactly the docs' figure. In the last
column, paths after the first are under `data/attention-climb-20261208/`.

| Figure in the docs | Recomputed | File here | Original under lamp-vision-evals |
|---|---|---|---|
| Fine-tune, bar 0.4, per second, gated: IS1009a 75.4% caught / 2.6% false | Same: 494 of 655 seconds / 67 of 2,535 | `per-second-counts.txt` | `data/attention-climb-20261208/RESULTS.md` (text only) |
| ES2004a 75.1% / 2.4% | Same: 538 of 716 / 79 of 3,334 | `per-second-counts.txt` | `RESULTS.md` |
| 2-s stretches at the same bar: 94.8% / 0.9% | Same: 272 of 287 stretches / 9 of 1,041 | `stretch-counts.txt`, `originals/all-is1009a-eval-valbar.txt` | `asd-ft-var-ft2-all-is1009a/eval-valbar.txt` |
| ... and 94.5% / 2.1% | Same: 293 of 310 / 29 of 1,398 | `stretch-counts.txt`, `originals/all-es2004a-eval-valbar.txt` | `asd-ft-var-ft2-all-es2004a/eval-valbar.txt` |
| **Bar 0 "about 81% at 4.1 and 4.4%" false (worded, see below)** | Gated: IS1009a 80.5% (527 of 655) at 4.1% (105 of 2,535); ES2004a 81.7% (585 of 716) at 4.4% (148 of 3,334) | `per-second-counts.txt` | `RESULTS.md`, last lines |
| RESULTS.md, bar 0 per second ungated: 80.8 / 4.4 and 82.1 / 4.5 | Same: 529 of 655 / 111 of 2,535; 588 of 716 / 151 of 3,334 | `per-second-counts.txt` | `RESULTS.md` |
| Bar 0.4 picked on validation only | Gated, half the frames: 69.4% (1,426 of 2,055 windows) at 1.94% (167 of 8,603) | `validation-counts.txt`, `originals/validation-all.json` | `asd-ft2-valdump/all.json` |
| `npu.md`: the 2-meeting fine-tune, 69.3 and 68.4% | Same, bar 0.25 gated: 454 of 655 / 57 of 2,535 (2.2%); 490 of 716 / 56 of 3,334 (1.7%) | `per-second-counts.txt` | `RESULTS.md` |
| AVA table, #9796's rule 75.6 / 16.7 | Same: 217 of 287 / 174 of 1,041 | `ava-table-counts.txt` | every `asd-var-*/eval.txt` |
| #9827's first read: 85.0 / 1.5, 88.5 / 2.9, 92.7 / 4.3 | Same: 244 / 16, 254 / 30, 266 / 45 | `ava-table-counts.txt`, `originals/ava-variants/asd-var-base.txt` | `asd-var-base/eval.txt` (bar 0 only) |
| + lookahead, boxes moved: 88.9 / 2.0, 92.7 / 3.2, 93.7 / 4.6 | Same: 255 / 21, 266 / 33, 269 / 48 | as above, `asd-var-la5i` | `asd-var-la5i/eval.txt` |
| + a lone face every half second: 88.5 / 0.9, 90.9 / 1.6, 94.4 / 3.1 | Same: 254 / 9, 261 / 17, 271 / 32 | as above, `asd-var-final` | `asd-var-final/eval.txt` |
| YuNet on every frame: 88.2 / 0.9, 91.6 / 1.8, 94.1 / 2.6 | Same: 253 / 9, 263 / 19, 270 / 27 | as above, `asd-var-rp1la5` | `asd-var-rp1la5/eval.txt` |
| One frame in two: 80.8 / 1.1, 83.3 / 2.1, 86.4 / 3.0 | Same: 232 / 11, 239 / 22, 248 / 31 | as above, `asd-var-la5i-every2` | `asd-var-la5i-every2/eval.txt` |
| "loses 8 points" | Same at bar 0: 255 to 232 of 287 stretches, 23 (8.0 points); at −0.1, 27 (9.4); at −0.2, 21 (7.3) | `ava-table-counts.txt` | as the two rows above |
| All 25 arriving: 89.2 / 2.2, 91.6 / 2.8, 93.4 / 4.9; 86.1 / 1.1 at bar 0.1 | Same: 256 / 23, 263 / 29, 268 / 51; 247 / 11 | as above, `asd-var-v2-25` | `asd-var-v2-25/eval.txt` |
| **21 of 25 arriving (as shipped): 86.8 / 1.2, 88.9 / 2.7, 91.3 / 4.2 (label, see below)** | Same: 249 / 13, 255 / 28, 262 / 44 | as above, `asd-var-v2-21`; `originals/ava-weights-ad7d19da24-is1009a-eval-fine.txt` | `asd-var-v2-21/eval.txt`, `asd-ft-var-base-is1009a/eval-fine.txt` |
| A listener's false reads at bar 0: 1.6% | Same: 13 of 801 | `ava-table-counts.txt` | `asd-var-v2-21/eval.txt` |
| 21 arriving, a lone face every half second: 83.6 / 1.0, 87.1 / 1.4, 90.2 / 3.1 | Same: 240 / 10, 250 / 15, 259 / 32 | as above, `asd-var-v2-hop-21` | `asd-var-v2-hop-21/eval.txt` |
| The offline study: 90.6 / 1.0 (bar 0), 95.8 / 2.0 (bar −0.2) | Same: 260 / 10; 275 / 21 | `ava-table-counts.txt` (folder `asd`), `originals/offline-study-sweep.txt` | `asd-sweep.txt` (lines `W1.0 test`) |

In the AVA rows, the counts are caught of 287 talk stretches / false of
1,041 silent ones, at bars 0, −0.1 and −0.2. The saved `eval.txt` files hold
bar 0 (and −0.5, −1, −2, 0.5 and up), not −0.1, −0.2 or 0.1. For the
shipped row, `asd-ft-var-base-is1009a/eval-fine.txt` holds them too: that
run's reads are byte for byte `asd-var-v2-21`'s. For the other rows,
`ava-table-counts.txt` is their only saved source. Its bar 0 lines match the
saved files.

## What to word differently

- **"Bar 0 gave about 81% at 4.1 and 4.4%".** The false figures are bar 0's
  gated ones, as the sentence says. The catch is two numbers, 80.5% and
  81.7%. RESULTS.md's table row at bar 0 (80.8 / 4.4 and 82.1 / 4.5) is the
  ungated read, a different scoring; both are right for their own. Give the
  gated counts exactly.
- **"As shipped".** That row is the replay of #9827 at ad7d19da24 (8 Dec,
  17:04): `asd-var-v2-21`'s reads are byte for byte those of
  `asd-ft-var-base-is1009a`, the AVA weights through that replay in
  RESULTS.md's first fine-tune table. #9827 changed the read after that:
  the slots centred on the frames and the reads kept on a 1 s grid
  (9c24357052, 18:52). A later run of 21 of 25 arriving, `asd-var-v4-21`
  (17:56), gives 86.4% (248) / 1.2% (13) at bar 0, 88.5% (254) / 2.8% (29)
  at −0.1 and 90.9% (261) / 4.4% (46) at −0.2, but which build made it is
  not written in its files, so this folder cannot give the merged code's
  numbers. "As at ad7d19da24" is what the files support.
- **The fine-tune's figures** (per second, stretches) ran on the replay of
  #9827 at ad7d19da24 (RESULTS.md and `asd_ft_variant.sh` say so), from
  before the centred slots, not on the merged code, with the pinned head
  (`asd_head_f32.bin`, SHA-256 `20080c02...`, `asd::HEAD_SHA256`).

## Files here

- `per-second-counts.txt`: the recount by `asd_sec_eval.py`, as is, for the
  14-meeting fine-tune (bars 0, 0.4, 0.65) and the 2-meeting one (0, 0.25,
  0.5), gated and ungated.
- `stretch-counts.txt`: the recount by `asd_ft_eval.py`'s own `run()` at W 1 s,
  bars 0 and 0.4, from the saved per-frame scores.
- `validation-counts.txt`: `asd_sec_bars.py`'s pick, re-run, and the
  windows behind it as counts.
- `ava-table-counts.txt`: the recount by `asd_eval.py`'s own `run()` at W 1 s,
  bars 0, −0.1, −0.2 and 0.1, one folder per table row (the mapping is at its
  top).
- `originals/`: byte-for-byte copies of the result files named above
  (numbers, meeting ids and close-up letters only; their sha256 below).
- `inputs-sha256.txt`: the sha256 of every input the recounts read (the
  replay's reads, the per-frame scores, the validation dump, the seated
  widths, the truths, the looks, the scoring scripts, the head). Hashes
  only: none of those files is here.

The wrappers that call `run()` and `main()` are a few lines each and only
set the folder and the bars; nothing in the scoring was changed.

## Originals, full sha256

Paths are under lamp-vision-evals `data/attention-climb-20261208/`.

| File | sha256 |
|---|---|
| `RESULTS.md` | `6eda67fcaffc2095de706d9b8a66f46f72f47f9946bba36fa3c0480f95c85760` |
| `ASD.md` | `40e7656f22a364bedaa1b13be4d5c5966973f280815673bc321ae16609af0536` |
| `asd-sweep.txt` | `8b05d3da54167038e01fd3e2fb81add315c6df8c8816676076988b3f1d6d2cec` |
| `asd-ft-var-ft2-all-is1009a/eval-valbar.txt` | `4691c8476324befe7506d80e07d5c02cf14debff2ba599e5fca98d1ad59f7900` |
| `asd-ft-var-ft2-all-es2004a/eval-valbar.txt` | `eba650eed300663669e63e2592e435b392e7d328020d909c5b010e0af679840f` |
| `asd-ft2-valdump/all.json` | `3f3592f2431b6dd24f3e02321e66ccc917e379493dd574b741d7683ddef77879` |
| `asd-ft2-valdump/all.val.json` | `5904cdb402b2539589586493d9549dd606ad081b037dadb6628d6adb49d13fa3` |
| `asd-var-base/eval.txt` | `f68e2293a2a8085b3607f63d10b789b40e842b67d1b8f00691e9a20b0f617901` |
| `asd-var-la5i/eval.txt` | `9dfb3fc1ea3cf0517131b3535d4a98501cd183e7317a80be15a16cfbf6565279` |
| `asd-var-final/eval.txt` | `d59688a5cdb203d0b3d1194fa61d87847597c5f7527f9726ae99031c41eda218` |
| `asd-var-rp1la5/eval.txt` | `02ed269acd8edc46e5b4cdf7807c1437a12276d2052468a2196258b14cf4cbeb` |
| `asd-var-la5i-every2/eval.txt` | `bac85cb73d3ac1a550016a3cf4f2750d377f2ed8af5173ceecc9ac0ebb412417` |
| `asd-var-v2-25/eval.txt` | `72355040c710ea33975e57fd3e8f8884ab084944e0cc2a902286e5e3f11c1e1b` |
| `asd-var-v2-21/eval.txt` | `d05d40f0dc6b1d41c449c2451911d84ee60eabd7d2e48c33af348098f541c139` |
| `asd-var-v2-hop-21/eval.txt` | `2fed1d169c7bb3a7cd71a6f35aa68382930a6681e25d3f884dce76f2957751b9` |
| `asd-var-v4-21/eval.txt` | `5186c0374476fbb12d1e60fe072f7dcf8555dbd4514ff1daf4ed9f33c8fa0832` |
| `asd-ft-var-base-is1009a/eval-fine.txt` | `528e0082acd03dfafc95e4c305cb707d75a56224cec683a2afb6e539fbe9bd3d` |

## Off the repository

AMI's video, audio, crops and MFCCs, the replays' reads and per-frame
scores, the truths and the models stay on the vision builder's Mac and are
not committed. The scoring scripts are in lamp-vision-evals
`tools/attention_climb/`.
