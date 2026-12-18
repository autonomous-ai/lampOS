# hsemotion_enet_b0_desk_224_int16.nb

The expression model `pai-npu`'s `expression` op runs for the eyes' mood read (#1671, docs/npu.md, docs/eyes.md):
HSEmotion's EfficientNet-B0 with eight AffectNet expressions (anger, contempt, disgust, fear, happiness, neutral,
sadness, surprise, in that order), its last layer learned again by us on desk-size faces (18 Dec 2026), converted
for the A733's NPU at 224 square, int16 inside.

| | |
|---|---|
| File | `hsemotion_enet_b0_desk_224_int16.nb`. Not in git: a part's models come from the Store (`expression/`), and `--faces-expression-model PATH` takes it by path for development |
| Pin | `pai_npu::faces::EXPRESSION_MODEL_FILE`, `_BYTES`, `_SHA256`; the size and SHA-256 are in `../training/npu-yunet/expression/SIZES` and `SHA256SUMS` |
| Input | the face's u8 bytes, `[1, 224, 224, 3]`, red, green and blue interleaved; a pre-process node inside does ImageNet's `(v / 255 - mean) / std` |
| Output | `[1, 8]`, the eight expressions' logits (head `hsemotion-8`, as before) |
| Made from | `hsemotion_enet_b0_desk.onnx`, 16,039,595 bytes, SHA-256 `4dc7a62507046be5c280105a659bde1207de3cb85cca3532df1fba62ecc26573`: HSEmotion's `enet_b0_8_best_vgaf.onnx` (SHA-256 `fa07e841…c898`) with only `classifier.0.weight` and `classifier.0.bias` replaced (`../training/expression-desk/`) |
| Conversion | `../training/npu-yunet/convert_expression.sh` with `SIDES=224 QS=i16 NAME=hsemotion_enet_b0_desk`, ACUITY 6.30.22, int16 dynamic fixed point, for VIP9000NANODI_PID0X1000003B (`../training/npu-yunet/expression/README.md`) |

## What it was trained on, and under which licence

| Part | Trained on | Licence |
|---|---|---|
| Everything but the last layer: HSEmotion's (Andrey Savchenko), unchanged | AffectNet (HSEmotion's own training, on VGGFace2-pretrained weights) | code and weights Apache-2.0 as published; AffectNet itself is research-only, and the product owner approved AffectNet-trained mood models on 15 Dec 2026 ([#10529 c7726443908](https://github.com/autonomous-ai/physical-ai/issues/10529#issuecomment-7726443908)) |
| The last layer (1280 x 8 weights, 8 biases): ours | RAF-DB basic train (11,398 photos, Hugging Face mirror `elipaluma/RAF-DB_Kaggle`) and AffectNet-short train (23,199 photos, mirror `Mauregato/affectnet_short`), each shrunk to a desk face's size, cut as the eyes cut it | RAF-DB: research, non-commercial; AffectNet: research, academic licence. The owner's position on models we train ourselves on restricted sets: [#8964 c7819003348](https://github.com/autonomous-ai/physical-ai/issues/8964#issuecomment-7819003348) ("we just use model we traied ourselves using un license datasets, that reduces risks") |

No dataset, picture or face is shipped: only the weights. The sets were used for training only; every held-out
figure comes from other people (RAF-DB test, AffectNet-short val, CREMA-D actors 1025-1048, UTA-RLDD drivers n-z,
DAiSEE test, our desk sessions).

## How to make it again

`../training/expression-desk/README.md` gives the commands: the desk-size faces (`desk_faces.py`), the layer
(`train_head.py`, deterministic: two runs gave the same weights to the bit), the ONNX (`write_head.py`, which
reproduced the SHA-256 above), then the conversion.
