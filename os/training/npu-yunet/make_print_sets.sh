#!/bin/bash
# SFace's non-personal calibration and check crops, made on this Mac by the
# eyes' own alignment (align_dump over lamp_eyes::who::align). Only these
# (generated faces on public COCO desk pictures) may go to the conversion
# host.
#
# Sets: calibration from generated faces 1-330 (plain, plain with glasses,
# hard, hard with glasses); held out from faces 341-410 (the same four), and
# "kept": enrolment-like plain crops of 341-410, the kept prints the check
# compares likeness to.
#
# align_dump: lampOS's `cargo build --release -p lamp-eyes --example
# align_dump` (crates/eyes/examples/align_dump.rs), the eyes' own
# `Picture::from_rgb` and `who::align`.
#
# Usage: make_print_sets.sh <work dir> <align_dump binary> <face_detection_yunet_2023mar.onnx>
#        <generated faces dir (sNNNN.jpg)> <backgrounds dir (obj-NN.jpg, nolook-NN.jpg)>
# PYTHON names the Python with numpy, opencv and onnxruntime (default python3).
set -euo pipefail
W=$(mkdir -p "$1" && cd "$1" && pwd)
AD=$(realpath "$2")
Y=$(realpath "$3")
F=$(realpath "$4")
BG=$(realpath "$5")
T=$(cd "$(dirname "$0")" && pwd)
PY="${PYTHON:-python3} -I"
list() { local IFS=,; echo "$*"; }
CAL_BG=$(list $(printf "obj-%02d " $(seq 1 36)) $(printf "nolook-%02d " $(seq 1 10)))
HO_BG=$(list $(printf "obj-%02d " $(seq 37 45)) $(printf "nolook-%02d " $(seq 11 13)))
cd "$W"
mkdir -p pics sets
[ -f glasses_faces/manifest.jsonl ] || $PY "$T/add_glasses.py" --model "$Y" --faces "$F" --face-ids 1-410 --out glasses_faces

plain() { [ -f "pics/$1/manifest.jsonl" ] || $PY "$T/make_set.py" --model "$Y" --faces "$2" --face-ids "$3" --backgrounds "$BG" --bg-names "$4" --count "$5" --seed "$6" --out "pics/$1"; }
hard() { [ -f "pics/$1/manifest.jsonl" ] || $PY "$T/make_hard_set.py" --model "$Y" --faces "$2" --face-ids "$3" --backgrounds "$BG" --bg-names "$4" --count "$5" --seed "$6" --face-rows 0.09,0.22 --out "pics/$1"; }
G=glasses_faces
plain calib_plain "$F" 1-330 "$CAL_BG" 300 20261205
plain calib_plain_g "$G" 1-330 "$CAL_BG" 150 20261206
hard calib_hard "$F" 1-330 "$CAL_BG" 300 41
hard calib_hard_g "$G" 1-330 "$CAL_BG" 150 42
plain kept "$F" 341-410 "$HO_BG" 140 55
plain heldout_plain "$F" 341-410 "$HO_BG" 120 51
plain heldout_plain_g "$G" 341-410 "$HO_BG" 60 52
hard heldout_hard "$F" 341-410 "$HO_BG" 160 53
hard heldout_hard_g "$G" 341-410 "$HO_BG" 80 54
rm -rf pics/*/tensors

crops() { $PY "$T/make_print_set.py" --pictures "pics/$1" --yunet "$Y" --align-dump "$AD" --faces all --set "$1" --prefix "${1}_" --out "sets/$2" "${@:3}"; }
if [ ! -f sets/heldout/manifest.jsonl ]; then
  rm -rf sets/calib sets/kept sets/heldout
  for s in calib_plain calib_plain_g calib_hard calib_hard_g; do crops $s calib; done
  crops kept kept --least-rows 0.14
  for s in heldout_plain heldout_plain_g heldout_hard heldout_hard_g; do crops $s heldout; done
fi
for s in calib heldout kept; do
  echo "$s: $(wc -l < sets/$s/manifest.jsonl) crops"
done
