#!/bin/bash
# The face mesh's int16 calibration again, with hard crops added
# (make_hard_set.py: small, dim, tilted, turned, covered, blurred faces),
# after convert_mesh.sh. Writes the new table and .nb to <SN>/work/run/mesh/out-hard/,
# and its ACUITY simulation against float on held-out hard and plain crops.
#
# Usage: convert_mesh_hard.sh <SN> <face_detection_yunet_2023mar.onnx> <faces dir> <backgrounds dir>
set -euo pipefail
SN=$(cd "${1:?usage}" && pwd)
YUNET=$(realpath "$2"); FACES=$(realpath "$3"); BGS=$(realpath "$4")
TOOLS=$(cd "$(dirname "$0")" && pwd)
TARGET=VIP9000NANODI_PID0X1000003B
. "$SN/env.sh"
PY="$SN/venv/bin/python -I"
ACU="$SN/acu.sh"
PEG='python3 $ACUITY_PATH/pegasus.py'
R=$SN/work/run
M=$R/mesh
S=$M/hard
log() { printf '\n== %s %s\n' "$(date -u +%H:%M:%S)" "$*"; }
list() { local IFS=,; echo "$*"; }
mkdir -p "$S" "$M/out-hard"
CAL_BG=$(list $(printf "obj-%02d " $(seq 1 36)) $(printf "nolook-%02d " $(seq 1 10)))
HO_BG=$(list $(printf "obj-%02d " $(seq 37 45)) $(printf "nolook-%02d " $(seq 11 13)))

if [ ! -f "$S/heldout_plain.txt" ]; then
  log "pictures: plain (as convert_mesh.sh) and hard"
  $PY "$TOOLS/make_set.py" --model "$YUNET" --faces "$FACES" --face-ids 1-330 \
    --backgrounds "$BGS" --bg-names "$CAL_BG" --count 300 --seed 20261204 --out "$S/calib_plain_pictures"
  $PY "$TOOLS/make_set.py" --model "$YUNET" --faces "$FACES" --face-ids 341-410 \
    --backgrounds "$BGS" --bg-names "$HO_BG" --count 150 --seed 4120613 --out "$S/heldout_plain_pictures"
  $PY "$TOOLS/make_hard_set.py" --model "$YUNET" --faces "$FACES" --face-ids 1-330 \
    --backgrounds "$BGS" --bg-names "$CAL_BG" --count 450 --seed 31 --out "$S/calib_hard_pictures"
  $PY "$TOOLS/make_hard_set.py" --model "$YUNET" --faces "$FACES" --face-ids 341-410 \
    --backgrounds "$BGS" --bg-names "$HO_BG" --count 200 --seed 32 --out "$S/heldout_hard_pictures"
  $PY "$TOOLS/make_mesh_set.py" --pictures "$S/calib_plain_pictures" --yunet "$YUNET" --faces all --out "$S/calib_plain"
  $PY "$TOOLS/make_mesh_set.py" --pictures "$S/heldout_plain_pictures" --yunet "$YUNET" --faces largest --out "$S/heldout_plain"
  $PY "$TOOLS/make_mesh_set.py" --pictures "$S/calib_hard_pictures" --yunet "$YUNET" --faces largest --out "$S/calib_hard"
  $PY "$TOOLS/make_mesh_set.py" --pictures "$S/heldout_hard_pictures" --yunet "$YUNET" --faces largest --out "$S/heldout_hard"
  for s in calib_plain calib_hard heldout_plain heldout_hard; do
    ls "$S/$s/bytes" | sed "s#^#/work/mesh/hard/$s/bytes/#" > "$S/$s.txt"
  done
  cat "$S/calib_plain.txt" "$S/calib_hard.txt" > "$S/calib.txt"
  rm -rf "$S"/*_pictures/tensors
fi
CAL_N=$(wc -l < "$S/calib.txt")

D=$M/i16h
mkdir -p "$D"
cp -n "$M/base/mesh.json" "$M/base/mesh.data" "$D/"
LID=$(sed -n 's/^ *- lid: *//p' "$M/base/generated_inputmeta.yml" | head -1)
$PY "$TOOLS/make_inputmeta.py" interleaved-u8 "$LID" /work/mesh/hard/calib.txt "$D/calib.yml" --mesh
for s in heldout_plain heldout_hard; do
  $PY "$TOOLS/make_inputmeta.py" interleaved-u8 "$LID" /work/mesh/hard/$s.txt "$D/$s.yml" --mesh
done
if [ ! -f "$D/mesh_i16h.quantize" ]; then
  log "quantize int16 on $CAL_N crops (plain and hard)"
  $ACU "cd mesh/i16h && $PEG quantize --model mesh.json --model-data mesh.data --device CPU --with-input-meta calib.yml --rebuild --model-quantize mesh_i16h.quantize --quantizer dynamic_fixed_point --qtype int16 --algorithm normal --batch-size 1 --iterations $CAL_N > quantize.log 2>&1"
  grep -q "Error(0)" "$D/quantize.log"
fi
for table in i16:../i16/mesh_i16.quantize i16h:mesh_i16h.quantize; do
  IFS=: read -r label path <<< "$table"
  for s in heldout_plain heldout_hard; do
    out=$M/npz-hard/${label}_$s
    if [ ! -d "$out" ]; then
      n=$(wc -l < "$S/$s.txt")
      log "simulate $label on $s ($n crops)"
      $ACU "cd mesh/i16h && rm -rf inf && $PEG inference --model mesh.json --model-data mesh.data --model-quantize $path --dtype quantized --device CPU --with-input-meta $s.yml --postprocess dump_results --iterations $n --batch-size 1 --output-dir inf > inference.log 2>&1"
      $PY "$TOOLS/acuity_run.py" "$D/inf" "$S/$s.txt" "$R" "$out" --outputs landmarks --input-scale 0.00392156862745098
      rm -rf "$D/inf"
    fi
  done
done
log compare
for s in heldout_plain heldout_hard; do
  $PY "$TOOLS/compare_mesh.py" --set "$S/$s" --onnx "$M/model/mesh_cut.onnx" \
    --run "int16 first table=$M/npz-hard/i16_$s" --run "int16 with hard crops=$M/npz-hard/i16h_$s" \
    --out "$M/out-hard/check_$s.json" | tee "$M/out-hard/check_$s.md"
done
if [ ! -f "$D/wksp/mesh_i16h_nbg_unify/network_binary.nb" ]; then
  log "export int16 (hard) for $TARGET"
  $ACU "cd mesh/i16h && rm -rf wksp && $PEG export ovxlib --model mesh.json --model-data mesh.data --dtype quantized --model-quantize mesh_i16h.quantize --target-ide-project linux64 --with-input-meta calib.yml --output-path wksp/mesh_i16h/mesh_i16h --save-fused-graph --pack-nbg-unify --optimize $TARGET --viv-sdk \$VIV_SDK > export.log 2>&1"
  grep -q "Error(0)" "$D/export.log"
fi
W=$D/wksp/mesh_i16h_nbg_unify
cp "$W/network_binary.nb" "$M/out-hard/face_mesh_v2_256_int16_hard.nb"
cp "$W/nbg_meta.json" "$M/out-hard/face_mesh_v2_256_int16_hard.nbg_meta.json"
cp "$D/mesh_i16h.quantize" "$M/out-hard/face_mesh_v2_256_int16_hard.quantize"
$PY "$TOOLS/nbg_io.py" meta "$W/nbg_meta.json" "$M/out-hard/face_mesh_v2_256_int16_hard.nb" "$M/out-hard/face_mesh_v2_256_int16_hard.tensors.json" --mesh
( cd "$M/out-hard" && sha256sum *.nb > SHA256SUMS )
log "done: $M/out-hard"
