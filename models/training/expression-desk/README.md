# The expression model's desk-size last layer (#1671, 18 Dec 2026)

HSEmotion's EfficientNet-B0 (`enet_b0_8_best_vgaf.onnx`, the model `pai-npu`'s `expression` op ran before) was
trained on faces photographed at full size. At the desk the lamp sees a face about 50 px tall in its 320x240 look,
and enlarged to 224 that face reads sad poorly (RAF-DB's sad faces 66% under the friend's judgement, AffectNet's
41%). These tools learn the model's last layer again (1280 -> 8, the same eight expressions in the same order) on
faces cut as the eyes cut them at desk size. Everything before that layer is HSEmotion's, unchanged, so the model
is the same graph: the same NPU conversion, the same NPU time, and no CPU added. `models/expression/SOURCE.md`
records the result and its licences.

## The sets (training only; the held-out people are never used here)

| Set | What is used | Licence as published |
|---|---|---|
| RAF-DB basic, train split (Hugging Face mirror `elipaluma/RAF-DB_Kaggle`) | 11,398 of 12,271 photos with a face found at desk size; 7 expressions | research, non-commercial |
| AffectNet-short, train split (Hugging Face mirror `Mauregato/affectnet_short`, 23,233 photos) | 23,199 with a face found; 8 expressions | AffectNet's research, academic licence |

The owner's word on AffectNet-trained mood models (15 Dec, relayed on #10529 c7726443908) and on heads we train
ourselves on restricted sets (#8964 c7819003348: "we just use model we traied ourselves using un license datasets")
covers this: no restricted model's weights are shipped; the layer is ours, trained on these sets.

## How it was made

Each photo is made into a 320x240 frame with the face 52 px (RAF-DB) or 64 px (AffectNet) tall, as
lamp-vision-evals `tools/mood/make_frames.py` makes the test sets. Then, with Python 3.12, numpy, onnx, onnxruntime,
OpenCV 4.x and torch (CPU):

    python3 -I desk_faces.py enet_b0_8_best_vgaf.onnx face_detection_yunet_2023mar.onnx RAFDB_FRAMES/52 RAFDB_FRAMES/labels.tsv raf.npz
    python3 -I desk_faces.py enet_b0_8_best_vgaf.onnx face_detection_yunet_2023mar.onnx AFFECTNET_FRAMES/64 AFFECTNET_FRAMES/labels.tsv aff.npz
    python3 -I train_head.py enet_b0_8_best_vgaf.onnx head.npz raf.npz aff.npz --lam 1e-3 --epochs 15
    python3 -I write_head.py enet_b0_8_best_vgaf.onnx head.npz hsemotion_enet_b0_desk.onnx

- `desk_faces.py`: YuNet's largest face in each frame (OpenCV's FaceDetectorYN on the eyes' model; its boxes equal
  the eyes' own reads' on 80 of 80 frames checked), the box square on its longer side, enlarged to 224 as
  `expression::Cut::bytes` does, and B0's pooled 1280 features.
- `train_head.py`: the layer starts from HSEmotion's and is held near it (`lambda` 1e-3), class weights balance the
  eight; Adam, 15 epochs, seed 0, CPU. Run twice, it gave the same weights to the bit.
- `write_head.py`: the layer into the original graph; `hsemotion_enet_b0_desk.onnx` is 16,039,595 bytes,
  SHA-256 `4dc7a62507046be5c280105a659bde1207de3cb85cca3532df1fba62ecc26573`.
- The NPU conversion is `../npu-yunet/convert_expression.sh` with `SIDES=224 QS=i16 NAME=hsemotion_enet_b0_desk`
  (`../npu-yunet/expression/README.md`).

## How it was chosen (lamp-vision-evals `data/mood-sad-head-20261218/`)

- Five layers were learned (the pull `lambda` 1e-2, 1e-3, 1e-4, 0, and 1e-3 for 15 epochs; with and without CREMA-D
  actors 1001-1024's calm clips). For each, the friend's levers (`os/crates/eyes/src/friend.rs`) were picked on the
  tuning people only: RAF-DB train's 4,000 desk-size reads (the layer's own scores out of fold, 5 folds) and CREMA-D
  actors 1001-1024. The rule: calm read right at least as often as the earlier model's choice (0.83), named reads
  at most 15% wrong, then the largest lowest of happy, sad and stressed. The 15-epoch layer scored highest (0.702;
  the others 0.693 to 0.659; the earlier model 0.614) and was chosen. With the rule that a low mood waits for the
  sitting's own calm face, added after, it scores 0.704 and the 10-epoch layer without the pull 0.706: within 0.002,
  so the choice stood.
- A whole-network fine-tune at desk size (3 epochs, RAF-DB and AffectNet train) scored 0.731 on that rule but read
  CREMA-D's talking, smiling actors happy 42 to 50 points less often on the tuning people, so it was not used.
- Held out (RAF-DB test, AffectNet val, CREMA-D actors 1025-1048, the drivers n-z, DAiSEE test and the desk
  sessions) the numbers are in docs/eyes.md, "The desk-size model".
