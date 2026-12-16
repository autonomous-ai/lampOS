# Perception Encoder Core S16 at 256 for the A733's NPU (`activity`, #10529)

The conversion's record for `pai-npu`'s `activity` op (docs/npu.md, "`activity`"): what `../convert_pe.sh` wrote
for the model this build pins (`pai_npu::faces`, `ACTIVITY_MODEL_FILE`, `ACTIVITY_MODEL_BYTES`,
`ACTIVITY_MODEL_SHA256`), so the pin can be checked against it.

- **The model:** Meta's Perception Encoder Core S16 image tower, `facebook/PE-Core-S16-384` through timm
  (`vit_pe_core_small_patch16_384.fb`, created at `img_size=256`), exported to ONNX with timm's fused attention
  off (`pe_core_s16_image_256.onnx`, SHA-256 `b2470b0f…54b9`; checked against torch, cosine 1.0). Weights
  Apache-2.0: the model card (`license: apache-2.0`) and facebookresearch/perception_models' `LICENSE.PE`. Trained
  by Meta on web image-text pairs and synthetic video captions.
- `SHA256SUMS` and `SIZES`: `pe_core_s16_image_256_int16.nb`, 47,265,664 bytes, as converted (ACUITY 6.30.22,
  int16 dynamic fixed point, `--algorithm normal`, target VIP9000NANODI_PID0X1000003B), with an IMAGE_RGB
  pre-process node taking the picture's u8 bytes, red, green and blue interleaved, and doing the model's
  `(v / 255 - 0.5) / 0.5`. All 1,073 of its operations run on the NPU (NT 600, SP 333, NN 113, GEMM 26, SH 1,
  the driver's table; none off it).
- `pe_core_s16_image_256_int16.nbg_meta.json`: its input (`[1, 256, 256, 3]` uint8: the 320x240 frame's short side
  scaled to 256, bilinear, the middle 256) and output (`image_embeds`, `[1, 384]`, int16 at fl 13, calibrated
  -3.54 to 3.34, not yet of length one) tensors.
- **Calibration:** 319 frames of 40 Charades segments (public home video, as the lamp's 320x240 JPEGs), none of
  the lamp kit's (`make_pe_set.py` in the vision evals).
- **Checked** against the float ONNX on 60 held-out Charades segments (476 frames; `../compare_pe.py`, the vision
  evals' `models/npu-pe/check_report.md` and `check_compare.json`):

  | run | frames | cosine with float p1 / p5 / p50 / min | read = float | read right |
  |---|---|---|---|---|
  | float ONNX | 476 | - | - | 59/60 |
  | int16, ACUITY's simulation (`normal`) | 476 | 0.938 / 0.954 / 0.977 / 0.920 | 55/60 | 54/60 |
  | int16, ACUITY's simulation (`kl_divergence`) | 476 | the same to 4 places | 55/60 | 54/60 |
  | the `.nb` on Vivante's simulator | 32 | 0.945 / 0.947 / 0.975 / 0.944 | 2/4 | 2/4 |

  KL calibration changes nothing at int16, so the loss is int16 precision inside the attention, not range
  clipping.
- **Memory:** the driver makes the network from the file (`CREATE_FROM_FILE`): about the file's 47 MB in the
  driver's memory while it is loaded, under 2 MB of buffers.
- **Not measured on a lamp** when this was recorded; the vision evals' `models/npu-pe/pack/` is a `run_on_lamp.sh`
  timing pack (three held-out frames, the float model's embeddings).

The frames' maker (`make_pe_set.py`, from the vision evals' `tools/activity` frames), the activity head given to
the comparison (`head.json`) and the pack are in the vision evals.
