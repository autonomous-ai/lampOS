# Perception Encoder Core B16 at 256 for the A733's NPU (`activity`, #10529)

The conversion's record for `pai-npu`'s `activity` op (os/docs/npu.md, "`activity`"): what `../convert_pe.sh` and
`../pe_variant.sh` wrote for the model this build pins (`pai_npu::faces`, `ACTIVITY_MODEL_FILE`,
`ACTIVITY_MODEL_BYTES`, `ACTIVITY_MODEL_SHA256`), so the pin can be checked against it. It replaces S16 (`../pe/`):
on the 712 items no head trained on, S16 read 564 (79.2%) and B16 reads 642 (90.2%), the goal's 90%.

- **For the Store:** `activity/VIP9000NANODI_PID0X1000003B/`, three files: `lamp-model.json`, `lamp-model.sig` and
  the `.nb`. Its manifest is
  `{"format":1,"kind":"npu-model","id":"pe-core-b16-image-256-b0split-int16-1","op":"activity","head":"pe-core-b16-image","board":"VIP9000NANODI_PID0X1000003B","file":"pe_core_b16_image_256_b0split_int16.nb","size":161861088,"sha256":"657f54a5dd2a28556de72a7eef83768f50f61e2838f899afec14ae808cb6df7d","licence":"Apache-2.0"}`.
  `pai-npu pack --key-file KEY --model pe_core_b16_image_256_b0split_int16.nb --id pe-core-b16-image-256-b0split-int16-1
  --head pe-core-b16-image --licence Apache-2.0 --op activity --out DIR` makes them, signed with the Store's key.
  It is under the op's 155 MiB bound (`model::MOST_ACTIVITY_MODEL_BYTES`). It is 3.4 times S16's download, and
  Backend's Store limits for a 162 MB file are to be asked.
- **The manifest's `licence` is the weights' alone.** `Apache-2.0` is Meta's licence for the encoder's weights. The
  int16 file's quantisation was calibrated on 319 Charades frames, and Charades' terms are non-commercial research.
  The calibration sets only the file's fixed-point positions and no weight is learned from it, but the frames
  shaped this file. `models/activity/SOURCE.md`, "Shipping to customers' lamps", has every source and where the
  question stands. If Backend asks for it, the file can be calibrated again on frames with commercial terms.
- `SHA256SUMS` and `SIZES`: `pe_core_b16_image_256_b0split_int16.nb`, 161,861,088 bytes, SHA-256
  `657f54a5dd2a28556de72a7eef83768f50f61e2838f899afec14ae808cb6df7d` (ACUITY 6.30.22, int16 dynamic fixed point,
  `normal` calibration on the same 319 Charades frames as S16, target VIP9000NANODI_PID0X1000003B).
- `pe_core_b16_image_256_b0split_int16.nbg_meta.json`: its input (u8 `[1, 256, 256, 3]`, interleaved RGB; the
  model's `(v / 255 - 0.5) / 0.5` is a pre-process node inside) and output (`image_embeds` `[1, 768]`, int16 at
  fl 12).
- **The model:** Meta's Perception Encoder Core B16 image tower, `facebook/PE-Core-B16-224` through timm
  (`vit_pe_core_base_patch16_224.fb`, made at `img_size=256`; 92.9 M parameters with the attention pool), exported
  to ONNX with timm's fused attention off by lamp-vision-evals `tools/activity/export_pe.py`
  (`pe_core_b16_image_256.onnx`, SHA-256 `ece6ed16f30790305fdc477b9748811309126a9e583fdf79983f68afe21d9950`;
  checked against torch on random inputs: largest difference 9.1e-7 of the output, cosine 1.000000). Weights
  Apache-2.0: the model card (`license: apache-2.0`) and facebookresearch/perception_models' `LICENSE.PE`. Trained by
  Meta on web image-text pairs and synthetic video captions.

## Its first block, rewritten for int16 (`../pe_block0_split.py`)

As in S16 (`../pe/README.md`), block 0's twelve heads' query-key products sit on large per-row offsets (the mean
rotated key's length per head runs from 7.5 to 202): one int16 tensor for all twelve would take its step from the
largest. The same exact rewrite, keys centred and each head's product and softmax apart, brings every head's
products within -43 to 43 (largest difference 3.0e-6 of the output in float, checked by the script).

## The commands

On the x86-64 host with the toolkit (`../setup_toolkit.sh`), in a work dir made by the vision evals'
`npu-tools/run_remote_mc.sh` (its `pe` model, the S16 sets):

    python -I ../export_pe.py vit_pe_core_base_patch16_224.fb 256 pe_core_b16_image_256.onnx
    python -I ../cut_static.py pe_core_b16_image_256.onnx pe_b16_cut.onnx 256
    python -I ../pe_block0_split.py pe_b16_cut.onnx pe_b16_b0split.onnx <sets>/pe/calib --check-dir <sets>/pe/heldout
    ONLY_SIM=1 ../convert_pe.sh <HN> pe_b16_b0split.onnx <sets>/pe <B16 head.json>
    touch <HN>/work/pe/i16/quantized.done
    NOSIM=1 NBSIM=1 ../pe_variant.sh <HN> i16 dynamic_fixed_point int16

The `.nb` is `<HN>/work/pe/i16/wksp/c_i16_nbg_unify/network_binary.nb`, kept as
`pe_core_b16_image_256_b0split_int16.nb`.

## What was checked

| run | frames | cosine with float p1 / p5 / p50 / min | read = float |
|---|---|---|---|
| int16, ACUITY's simulation, the 476 check frames | 476 | 0.9980 / 0.9987 / 0.9994 / 0.9953 | 58/60 segments |
| int16, ACUITY's simulation, the activity read's test fold | 1,557 | 0.9970 (p1) / - / 0.9992 / 0.9941 | 785/795 items |

The 476 check frames' 60 segments were in the heads' training: they check the conversion against float, not the
read's accuracy. **The read's accuracy** is the test fold of lamp-vision-evals `data/activity-npu-20261216/wide`, 712
items no head trained on: the head this build pins (`os/crates/eyes/src/doing_now/head.rs`) names the five
activities right on 642/712 (90.2%) through this `.nb`'s simulation, as in float (`models/activity/SOURCE.md`).

**Its run:** 1,151 operations, all on the NPU (NT 611, SP 388, NN 113, GEMM 37, SH 2: the pre-process and the keys'
subtraction). The driver's performance model gives 615.1 M cycles, 5.2 times S16's 118.9 M; it gives Light-ASD's
visual encoder 806.9 M cycles where `vpm_run` on lamp-6baf measured 299 ms at the median, so this one is about
228 ms a run at that ratio. It is not: on lamp-9e5f (16 Dec, lamp-vision-evals `data/activity-npu-20261216/kit`,
`timing`, `vpm_run`, 200 runs) it takes 435.2 ms at p50 and 447.0 ms at p95 (438.2 M cycles), 3.3 times S16's 132.4 ms:
8.3% of the NPU at one run each 5.25 s, 4.4% at one each 10 s. There it agreed with float at cosine 0.9981 or more on
the pack's three frames; loaded alone, the board's available memory fell 312 MB, and a cold load and first run took
832 ms (the load 413 ms).
