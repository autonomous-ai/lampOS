# Perception Encoder Core S16 at 256 for the A733's NPU (`activity`, #10529)

The conversion's record for `pai-npu`'s `activity` op (os/docs/npu.md, "`activity`"): what `../convert_pe.sh` and
`../pe_variant.sh` wrote for the model #10814 pinned first (`pai_npu::faces`, `ACTIVITY_MODEL_FILE`,
`ACTIVITY_MODEL_BYTES`, `ACTIVITY_MODEL_SHA256`). Kept as its record: this build pins Core B16 instead
(`../pe-b16/README.md`), which reads 642 of the 712 unseen items where S16 read 564.

- `SHA256SUMS` and `SIZES`: `pe_core_s16_image_256_b0split_int16.nb`, 47,276,976 bytes, SHA-256
  `1209c0b1c4b21acad5b621a631b31f459cde16a0d3139b83eb3d836c5b3692c0` (ACUITY 6.30.22, int16 dynamic fixed point,
  `normal` calibration on 319 Charades frames, target VIP9000NANODI_PID0X1000003B).
- `pe_core_s16_image_256_b0split_int16.nbg_meta.json`: its input (u8 `[1, 256, 256, 3]`, interleaved RGB; the
  model's `(v / 255 - 0.5) / 0.5` is a pre-process node inside) and output (`image_embeds` `[1, 384]`, int16 at
  fl 13).
- **For the Store:** `activity/VIP9000NANODI_PID0X1000003B/`, three files: `lamp-model.json`, `lamp-model.sig` and
  the `.nb`. Its manifest is
  `{"format":1,"kind":"npu-model","id":"pe-core-s16-image-256-b0split-int16-1","op":"activity","head":"pe-core-s16-image","board":"VIP9000NANODI_PID0X1000003B","file":"pe_core_s16_image_256_b0split_int16.nb","size":47276976,"sha256":"1209c0b1c4b21acad5b621a631b31f459cde16a0d3139b83eb3d836c5b3692c0","licence":"Apache-2.0"}`.
  `pai-npu pack --key-file KEY --model pe_core_s16_image_256_b0split_int16.nb --id pe-core-s16-image-256-b0split-int16-1
  --head pe-core-s16-image --licence Apache-2.0 --op activity --out DIR` makes them, signed with the Store's key.
  It was under the op's 46 MiB bound then (`model::MOST_ACTIVITY_MODEL_BYTES`, 155 MiB for B16). Its calibration
  frames are Charades': `models/activity/SOURCE.md`, "Shipping to customers' lamps", has every source and where the
  question stands.
- **The model:** Meta's Perception Encoder Core S16 image tower, `facebook/PE-Core-S16-384` through timm
  (`vit_pe_core_small_patch16_384.fb`, created at `img_size=256`), exported to ONNX with timm's fused attention off
  (`pe_core_s16_image_256.onnx`, SHA-256 `b2470b0f…54b9`; checked against torch, cosine 1.0). Weights Apache-2.0:
  the model card (`license: apache-2.0`) and facebookresearch/perception_models' `LICENSE.PE`. Trained by Meta on
  web image-text pairs and synthetic video captions (a note on the training data, not a licence).

## Its first block, rewritten for int16 (`../pe_block0_split.py`)

The first conversion (`pe_core_s16_image_256_int16.nb`, 47,265,664 bytes, SHA-256 `69f6b6f1…d9747`) agreed with
float at cosine p50 0.977, min 0.920 on 476 check frames (60 Charades segments outside the calibration set, but
in the first head's training: they measure the conversion against float, never the head's accuracy, which is
measured on the 712 unseen items below). KL-divergence calibration, `--MLE`, a calibration set
with MSR DailyActivity3D's desk framing, and leaving the last 2 or 4 blocks unrounded (emulated) all changed nothing.
Leaving only block 0's query-key products unrounded (emulated) gave p50 0.9997. In block 0, head 2 attends one-hot
with products up to about 150,000, while the other five heads' products sit on offsets of 50 to 4,000 and differ by
1 to 20 within a row; one tensor holds all six, so int16 gave it a step of 8 (fl -3) and erased those five heads.

The rewrite, on the static cut, changes nothing in float (largest difference 6e-6 of the output on 16 check
frames, checked by the script):
1. **Keys centred:** each head's mean rotated key (over tokens and the first 64 calibration frames) is subtracted
   from every key. Each row's products drop by the same `q_i . c`, which a softmax ignores. Heads 0, 1, 3, 4 and 5's
   products then lie within -11 to 20.
2. **Heads apart:** block 0's query-key product and softmax are done per head (6 MatMul, 6 Softmax, a Concat), so
   each head's products get their own fixed point.

## The commands

On the Mac (the vision evals' venv), then on the x86-64 host with the toolkit (`../setup_toolkit.sh`), in the
work dir the vision evals' `npu-tools/run_remote_mc.sh` makes (its `pe` model):

    python -I cut_static.py pe_core_s16_image_256.onnx pe256_cut.onnx 256
    python -I pe_block0_split.py pe256_cut.onnx pe256_b0split.onnx <sets>/pe/calib --check-dir <sets>/pe/heldout
    ONLY_SIM=1 convert_pe.sh <HN> pe256_b0split.onnx <sets>/pe <sets>/pe/head.json   # cut, import, quantise, simulate
    touch <HN>/work/pe/i16/quantized.done
    NOSIM=1 NBSIM=1 pe_variant.sh <HN> i16 dynamic_fixed_point int16                 # export, perf model, .nb sim

The `.nb` is `<HN>/work/pe/i16/wksp/c_i16_nbg_unify/network_binary.nb`, kept as
`pe_core_s16_image_256_b0split_int16.nb` (its meta beside it: `nbg_meta.json`).

`<sets>/pe` is `make_pe_set.py`'s output (Charades frames, public home video: 40 segments, 319 frames to calibrate;
60 others, 476 frames, to check against float), the same as for the first conversion.

## What was checked

| run | frames | cosine with float p1 / p5 / p50 / min | segment read = float |
|---|---|---|---|
| first conversion, ACUITY's simulation | 476 | 0.938 / 0.954 / 0.977 / 0.920 | 55/60 |
| this conversion, ACUITY's simulation | 476 | 0.9993 / 0.9994 / 0.9997 / 0.9991 | 60/60 |
| this `.nb` on Vivante's simulator | 32 | 0.9991 / 0.9993 / 0.9996 / 0.9991 | 4/4 |
| first conversion, ACUITY, the activity read's wider test set | 3,082 | 0.9505 / 0.9614 / 0.9828 / 0.8743 | 1,408/1,558 |
| this conversion, ACUITY, the same | 3,082 | 0.9992 / 0.9995 / 0.9997 / 0.9969 | 1,543/1,558 |

(The wider set: lamp-vision-evals `data/activity-npu-20261216/wide`, Charades, Stanford 40, HMDB51 and HAR; reads by
the first head.) **The read's accuracy** is measured there, on its test fold of 712 items no head trained on: the
head #10814 pinned with it names the five activities right on 564/712 (79.2%) through this `.nb`'s simulation, the first
head 503/712 through the first conversion's (`models/activity/SOURCE.md`, os/docs/eyes.md). The other routes tried, on the same 476 frames:

| route | cosine p50 / min | read = float | the driver's estimate |
|---|---|---|---|
| int16, `--MLE` | 0.977 / 0.920 | 55/60 | 118.0 M cycles |
| int16, calibrated with MSR near framing too (639 frames) | 0.9775 / 0.9205 | 54/60 | - |
| int16 hybrid: block 0's product and softmax kept float32 | 0.9997 / 0.9990 | 60/60 | 117.0 M cycles, 2 ops on the shader |
| bfloat16 throughout | 0.9977 / 0.9806 | 59/60 | the export fails for this target (`Fatal model generation error: 65280`) |
| float16 throughout | NaN (head 2's products pass 65,504) | 11/60 | 52.6 M, 81 ops on the shader |
| this rewrite, uint8 asymmetric | 0.526 / 0.427 | 12/60 | - |
| this rewrite, int8 per-channel | 0.508 / 0.400 | 11/60 | - |

ACUITY 6.30.22 offers per-channel and asymmetric quantisation at 8 and 4 bits only. The hybrid reads as well as the
rewrite; the rewrite is pinned because it keeps every operation int16 and its one shader op is the keys' subtraction.

**Its run:** 1,109 operations, all on the NPU (NT 605, SP 358, NN 113, GEMM 31, SH 2: the pre-process and the keys'
subtraction). The driver's performance model (`NN_EXT_SHOW_PERF=1` at export, summed by `../npu_perf.py`) gives
118.9 M cycles, 0.8% over the first conversion's graph (118.0 M, measured on its `--MLE` export: the same 1,073
operations, the same reads). The same model gives Light-ASD's visual encoder 806.9 M
cycles, where `vpm_run` on lamp-6baf measured 299 ms at the median: at that ratio this one would be about 44 ms. It is not:
on lamp-9e5f (16 Dec, lamp-vision-evals `data/activity-npu-20261216/kit/pack`, `vpm_run`, 200 runs) it takes 132.4 ms at
p50 and 145.3 ms at p95 (133.2 M cycles), the first conversion 132.1 ms and the hybrid 156.2 ms; its embedding agreed with
float's at cosine 0.9995 to 0.9996 on the pack's three frames there (the first conversion's 0.9439 to 0.9902).
