# The hand pose net (thumbs-up and index up)

pai-eyes uses a small net to read a thumbs-up and an index finger held up from a hand's 21 landmarks (the NPU's
MediaPipe hand landmarks, `os/docs/eyes.md`, "Gestures"). The net is ours: it was trained here, not taken from a
published model. Its weights are generated Rust constants in `os/crates/eyes/src/hands/pose_net/weights.rs`, which
`os/crates/eyes/src/hands/pose_net.rs` runs, so no model file ships.

| | |
|---|---|
| Shape | 63 numbers in (the 21 points from the wrist, x, y and depth, in palm lengths, the picture's up kept); two hidden layers of 64 and 32 (ReLU); 4 chances out (other, thumbs-up, index up, open palm). 6,208 multiply-adds |
| Made by | `classifier.py train` in `models/training/hand-pose/`: scikit-learn's `MLPClassifier` (seed 15, each class repeated to the largest's count), then `export_rust.py` |
| The weights it writes | `weights.rs`, SHA-256 `ada30b92b3bb97180c75f5703cfea21e0ed78e0613eee7c92d50efffd2da33ca` (with its licence header). They come from `clf-v4.npz` (51,915 bytes, SHA-256 `2abad4818e28ac053a542ce47499381492376282236f761b9f005c4e2f81a3b3`) |
| Its bar | a thumbs-up or an index up at a chance of 0.97 or more (`LEAST_SURE`) |

## What it learnt from

All of it as numbers: the landmarks the lamp's own hand path gives on each picture or frame. That path is MediaPipe's
palm detector and hand landmarks, OpenCV Zoo's 2023feb conversions (Apache-2.0), run in float on a Mac. No picture
is in the net or in this repository.

| Set | Licence | Used as | Hands |
|---|---|---|---|
| HaGRID, its 30k sample at 384p (`cj-mills/hagrid-sample-30k-384p` on Hugging Face, the 18 gestures of HaGRID v1): every still but those of a person with any still in the offline test or dev rows or in the gestures kit's played stills (17,743 dropped, 14,090 run, `static_more.py`). Each hand is labelled by the box it falls in (`like` thumbs-up, `one` index up, `palm`, `stop` and `four` open palm, the rest other) | HaGRID's own: its licensor's reworking of CC BY-SA 4.0, commercial use allowed (`HAGRID-LICENSE.txt`) | all four classes | 13,696, from 14,090 stills: 584 thumbs-up, 563 index up, 1,991 open palm, 10,558 other |
| AMI Meeting Corpus close-ups, ES2004a (people at a meeting table, nobody gesturing at a lamp) | CC BY 4.0 | other | 5,647 |
| HMDB51 clips of people who talk, eat, drink, chew, smile, laugh or smoke (the even-numbered half) | CC BY 4.0 from its lab; the clips are cut from movies and YouTube | other | 2,133 |
| Half of this lamp's own recordings of people at its desk | ours (people at the lamp's desk, recorded for its development) | other | 6,187 |

The other half of the desk video and HaGRID's test stills are held out. The net's numbers in `os/docs/eyes.md` are
measured on them: thumbs-up 156 of 167 (93.4%) and index up 145 of 157 (92.4%) of HaGRID's test stills with a near
face (the net of 15 Dec, 4,687 HaGRID hands at 0.95: 148 and 141), and none of either in 2.3 hours of the desk
video's held-out half.

## Licence of the weights

The weights are made from HaGRID, so they are offered under **CC BY-SA 4.0**
(https://creativecommons.org/licenses/by-sa/4.0/). That is the condition HaGRID's licence (its section 3(b)) sets on
material adapted from it: the same licence elements, or a BY-SA-compatible licence. `LICENSE.md` beside this file
holds the notice and the attribution.

## Attribution

- **HaGRID:** Alexander Kapitanov, Karina Kvanchiani, Alexander Nagaev, Roman Kraynov and Andrei Makhliarchuk,
  "HaGRID – HAnd Gesture Recognition Image Dataset", WACV 2024, pages 4572–4581; https://github.com/hukenovs/hagrid;
  licence https://github.com/hukenovs/hagrid/blob/master/license/en_us.pdf.
  - What was changed: the pictures were neither kept nor changed. The lamp's hand path read each hand's 21 landmarks
    from them, and a net was trained on those numbers.
- **AMI Meeting Corpus** (CC BY 4.0), https://groups.inf.ed.ac.uk/ami/corpus/.
- **HMDB51:** H. Kuehne, H. Jhuang, E. Garrote, T. Poggio and T. Serre, CC BY 4.0,
  https://serre-lab.clps.brown.edu/resource/hmdb-a-large-human-motion-database/.
- AMI and HMDB51 were both used the same way: landmarks read from frames, as the "other" class.

## The commands that made it

From `models/training/hand-pose/` (copies of `lamp-vision-evals/tools/gestures`), Python 3.9 with OpenCV 5.1,
onnxruntime 1.19.2 and scikit-learn 1.6.1, the hand models at `MODELS` (OpenCV Zoo's
`palm_detection_mediapipe_2023feb.onnx` and `handpose_estimation_mediapipe_2023feb.onnx`, SHA-256 checked by
`hands.py`):

    python3 -I static_more.py HAGRID_SAMPLE MODELS static-features-crop.jsonl plan.json hagrid-more.jsonl --workers 6
    python3 -I classifier.py train --hagrid hagrid-more.jsonl \
        --desk features-ami.jsonl features-hmdb.jsonl features-lamp.jsonl --out clf-v4.npz
    python3 -I export_rust.py --model clf-v4.npz --hagrid-test static-features-crop.jsonl \
        --crates ../../../os/crates --bar 0.97

`static-features-crop.jsonl` (the HaGRID test and dev rows), `plan.json` (the gestures kit's material) and the three
desk feature files are in `lamp-vision-evals/data/gestures-baseline-20261215` and `data/gestures-monitor-20261215`,
numbers only. `hagrid-more.jsonl` is SHA-256 `187adecf60f4dcf6a801ba8f0b7f5c1b2cfd7583009720b68b5217db1515081f`;
`classifier.py train` on it gives these weights bit for bit (checked by a second run).

Not used: HaGRIDv2's own MediaPipe landmarks (its annotations, 12,000 hands a class more): with the pictures' sizes
unknown, the net they made was no better on the held-out stills (thumbs-up 89.2%, index up 89.8% at 0.97).
