# The dark detector: YuNet tuned for the eyes' lifted dark pictures

The eyes look at a dark picture lifted after a plain look misses (`os/docs/eyes.md`, "A dark picture"). With the
NPU, that lifted look goes to the dark detector (`os/docs/npu.md`, "The dark detector"). This folder trains it.

The dark detector is YuNet 2023mar's own graph, the cut that `../npu-yunet/cut_yunet.py` makes, with new weights:
- the same 53,112 numbers in the same 53 convolutions;
- the same input (320x256, B, G, R, 0 to 255) and the same twelve outputs;
- the eyes' decode reads it as it reads YuNet.

`../npu-yunet/convert_yunet_dark.sh` converts it for the NPU, and `../npu-yunet/yunet-dark/` is the record of that
conversion. Nothing here runs on a lamp or ships in the image. No picture is kept in the repository, and no picture
was looked at: numbers only.

## What it learns from

Every training picture is laid out as the eyes lay out a camera frame: 320x240 in the top left of 320x256, the 16
spare rows black. It is then lifted exactly as the eyes lift a dark picture (`dark_data.lift`): mean luma over every
second row and column, a gain of min(110 / luma, 8), rounded and held at 255.

| Source | Use | Licence |
|---|---|---|
| WIDER FACE train, 12,880 photos with face boxes (the Hugging Face copy `CUHK-CSE/wider_face`, `data/WIDER_train.zip`, SHA-256 `e23b7612…5d6d59`) | Cut around one face so it is 16 to 140 px tall, then darkened on the GPU (`dark_data.degrade`): linear light scaled to a mean luma of 1.5 to 65 (log uniform), the shot noise of a full scale of 150 to 6,000 electrons and 0.5 to 4 electrons of read noise (a fifth with none), a colour cast, whole numbers. 30% go through a JPEG round trip at quality 70 to 95 | WIDER FACE's terms: non-commercial research use |
| DARK FACE (UG2+ 2021 Track 2 training set), 6,000 real night photos with face boxes (`DarkFace_Train_2021.zip`, SHA-256 `d30abbdc…093a2e`) | The 4,500 whose number is not a multiple of 4, cut around one face so it is 16 to 110 px tall (enlarged at most 3.5 times), their own noise kept. The 1,500 others are held out, never read here | The UG2+ challenge's terms: research use |
| COCO val2017, the 2,307 pictures with no person in their labels (SHA-256 `4f7e2ccb…f05`) | Four in five as pictures with nobody, darkened as WIDER's are; every fifth held out to measure false faces | COCO's: annotations CC BY 4.0, images under their Flickr licences |
| YuNet 2023mar, `face_detection_yunet_2023mar.onnx` (SHA-256 `8f2383e4…52fa4`) | The starting weights, and the teacher whose marks on the picture before it is darkened are the five landmarks' targets | MIT |

The product owner (16 Dec 2026): use whatever data reaches the goals and record each set's licence. WIDER FACE and
DARK FACE are research-only. A clean-up before a customer release has to replace them, or obtain their owners' leave.

## How it learns

`train_dark.py` uses YuNet's own kind of loss (libfacedetection.train's), on one GPU:
- **Assignment:** SimOTA gives each labelled face its cells. Candidates are within 2.5 strides of its centre and
  inside its box. The cost is the BCE of sqrt(cls x obj) plus 3 x -log IoU, and each face takes k cells, k set by its
  top 10 IoUs.
- **Objectness:** BCE on every cell. Cells inside a face too small to learn (under 14 px), or still black after the
  lift (a lifted mean luma under 12), are left out.
- **Face score:** BCE towards the IoU on assigned cells.
- **Boxes:** GIoU, weight 5.
- **Landmarks:** smooth L1 on the five marks, where the float YuNet found that face in the picture before it was
  darkened (WIDER only).
- **Batches:** each step has 64 pictures. About 45% are DARK FACE's, 25% the no-person pictures (their objectness
  weighted 3 times), and the rest WIDER's.
- **Schedule:** AdamW at 1e-3 (cosine to 2e-5, 300 warm-up steps), weight decay 5e-4 on the convolutions' weights.
- **Workers:** the data loaders use 4 CPU cores.

Every 500 steps it measures:
- **held out:** DARK FACE's held-out desk-framed crops, 990 of them, one face each, 0.2 of the picture tall. As the
  eyes look: a plain look with YuNet, then a lifted look with the candidate;
- **negatives:** the 462 held-out no-person pictures, darkened and lifted, with a face found by the candidate.
Each is taken at bars 0.6 to 0.8.

## Run it

On a Linux host with one GPU (Python 3.12, torch 2.6.0 cu124, numpy, opencv-python-headless, onnx, onnxruntime):

```sh
python -I train_dark.py --cut yunet_cut.onnx --wider WIDER_train.zip \
  --wider-gt wider_face_split/wider_face_train_bbx_gt.txt \
  --dark-jpg darkface/jpg --dark-labels darkface/label \
  --heldout-crops darkface/prepared/crops --heldout-index darkface/prepared/index.jsonl \
  --coco val2017.zip --coco-list no_person.txt --coco-share 0.25 --neg-weight 3 \
  --least-h 14 --dark-min-luma 12 --lr 1e-3 --iters 6000 --eval-every 500 --out run
python -I average.py dark.pt run/it4500.pt run/it5000.pt run/it5500.pt run/it6000.pt
python -I export_dark.py dark.pt yunet_cut.onnx yunet_dark_320x256_cut.onnx
python -I eval_ckpt.py yunet_cut.onnx darkface/prepared/crops darkface/prepared/index.jsonl val2017.zip no_person.txt dark.pt
```

- `yunet_cut.onnx` is `../npu-yunet/cut_yunet.py`'s cut of YuNet 2023mar.
- `darkface/jpg` holds DARK FACE's PNGs as JPEG q95 copies (lamp-vision-evals `data/dim-detector-20261216/scripts/darkface_jpg.py`).
- `no_person.txt` lists COCO val2017's pictures with no person label (its `instances_val2017.json`).
- `yunet_torch.py` runs the cut graph in torch, its weights under their ONNX names, and writes them back by name.
  On random pictures it matches onnxruntime to 4e-6.
