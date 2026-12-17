# The hand pose net (thumbs-up and index up)

pai-eyes uses a small net to read a thumbs-up and an index finger held up from a hand's 21 landmarks (the NPU's
MediaPipe hand landmarks, `os/docs/eyes.md`, "Gestures"). The net is ours: it was trained here, not taken from a
published model. Its weights are generated Rust constants in `os/crates/eyes/src/hands/pose_net/weights.rs`, which
`os/crates/eyes/src/hands/pose_net.rs` runs, so no model file ships.

| | |
|---|---|
| Shape | 63 numbers in (the 21 points from the wrist, x, y and depth, in palm lengths, the picture's up kept); two hidden layers of 64 and 32 (ReLU); 4 chances out (other, thumbs-up, index up, open palm). 6,208 multiply-adds |
| Made by | `classifier.py train` in `lamp-vision-evals/tools/gestures`: scikit-learn's `MLPClassifier` (seed 15, each class repeated to the largest's count), then `export_rust.py` |
| The weights it writes | `weights.rs`, SHA-256 `39d50caf8e3f5bee7912be6a0e08aa27b4ec8d820037a89730d8d922ca2f6b71` (with its licence header). They come from `clf-v3-nohmdb.npz` (51,915 bytes, SHA-256 `d9e21a565edee287996724e8ee3d11ca52c2bf4d1015f9d8aab854a268e72887`) |
| Its bar | a thumbs-up or an index up at a chance of 0.95 or more (`LEAST_SURE`) |

## What it learnt from

All of it as numbers: the landmarks the lamp's own hand path gives on each picture or frame. That path is MediaPipe's
palm detector and hand landmarks, OpenCV Zoo's 2023feb conversions (Apache-2.0), run in float on a Mac. No picture
is in the net or in this repository.

| Set | Licence | Used as | Hands |
|---|---|---|---|
| HaGRID, its 30k sample at 384p (`cj-mills/hagrid-sample-30k-384p` on Hugging Face, tagged `cc-by-sa-4.0` there, the 18 gestures of HaGRID v1). 600 stills a class were drawn; dropped from them: every still of a person with any still in the offline test or dev rows or in the gestures kit's played stills, and any still also in those rows (`hagrid-train-ids-drop-v3.txt`, 5,980). Each hand is labelled by the box it falls in (`like` thumbs-up, `one` index up, `palm`, `stop` and `four` open palm, the rest other) | HaGRID's own: its licensor's reworking of CC BY-SA 4.0, commercial use allowed (`HAGRID-LICENSE.txt`) | all four classes | 4,687, from 4,820 stills: 197 thumbs-up, 201 index up, 660 open palm, 3,629 other |
| AMI Meeting Corpus close-ups, ES2004a (people at a meeting table, nobody gesturing at a lamp) | CC BY 4.0 | other | 5,647 |
| HMDB51 clips of people who talk, eat, drink, chew, smile, laugh or smoke | unclear: its clips are cut from movies and YouTube, so the team uses it to evaluate only | not trained on (since 17 Dec; the net of 16 Dec learnt from 2,133 of its hands) | 0 |
| Half of this lamp's own recordings of people at its desk | ours (people at the lamp's desk, recorded for its development) | other | 6,187 |

The other half of the desk video and HaGRID's test stills are held out. The net's numbers in `os/docs/eyes.md` are
measured on them: thumbs-up 146 of 167 (87.4%) and index up 141 of 157 (89.8%) of HaGRID's test stills with a near
face, and none of either in 2.3 hours of the desk video's held-out half (AMI's IS1009a 55 minutes, half of HMDB51's
clips 29, half of the lamp's recordings 53: HMDB51 only measured on). The same net trained with HMDB51's 2,133 hands
(`clf-v3.npz`, 16 Dec) gave 148 (88.6%) and 141 (89.8%) on the same sets, at the same bar and chin zone. The score files
(`score-net-nohmdb-0.95.txt`, `score-net-16dec-with-hmdb-0.95.txt`) are attached to the pre-release
`lampos-rows-10818`.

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
- AMI was used as the "other" class: landmarks read from frames.
- **HMDB51** (H. Kuehne, H. Jhuang, E. Garrote, T. Poggio and T. Serre,
  https://serre-lab.clps.brown.edu/resource/hmdb-a-large-human-motion-database/) is not in the weights: only its
  held-out half's landmarks were used, to measure false gestures.

## The commands that made it

From `lamp-vision-evals/tools/gestures`, Python 3.9 with scikit-learn 1.6.1, the inputs in
`lamp-vision-evals/data/gestures-baseline-20261215` (`landmarks/`: numbers only):

    python3 -I classifier.py train --hagrid landmarks/hagrid-train-crop.jsonl \
        --drop-ids landmarks/hagrid-train-ids-drop-v3.txt \
        --desk landmarks/features-ami.jsonl landmarks/features-lamp.jsonl --out clf-v3-nohmdb.npz
    python3 -I export_rust.py --model clf-v3-nohmdb.npz --hagrid-test static-features-crop.jsonl \
        --crates ../../../os/crates --bar 0.95

The same command with `landmarks/features-hmdb.jsonl` added to `--desk` gives the net of 16 Dec (`clf-v3.npz`) bit
for bit, checked on 17 Dec. `classifier.py score --lamp` gives the numbers above.
