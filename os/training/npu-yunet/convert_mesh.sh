#!/bin/bash
# Face Mesh V2 (the eyes' --mouth-model) -> A733 NPU network binaries, int16
# and 8-bit, checked against the float model on crops made as the eyes make
# them. The same host, toolkit and rules as convert_yunet.sh, which must have
# run first in <SN> (it makes env.sh, acu.sh, the venv and the container).
#
# Usage: convert_mesh.sh <SN> <face_mesh_v2.onnx> <face_detection_yunet_2023mar.onnx> <faces dir> <backgrounds dir>
# Results: <SN>/work/run/mesh/out/. Delete <SN>/work/run/mesh to redo it.
set -euo pipefail
SN=$(cd "${1:?usage}" && pwd)
MESH=$(realpath "${2:?face_mesh_v2.onnx}")
YUNET=$(realpath "${3:?yunet onnx}")
FACES=$(realpath "${4:?faces}")
BGS=$(realpath "${5:?backgrounds}")
TOOLS=$(cd "$(dirname "$0")" && pwd)
TARGET=VIP9000NANODI_PID0X1000003B
SIM_JOBS=${SIM_JOBS:-3}
. "$SN/env.sh"
PY="$SN/venv/bin/python -I"
ACU="$SN/acu.sh"
PEG='python3 $ACUITY_PATH/pegasus.py'
R=$SN/work/run
M=$R/mesh
log() { printf '\n== %s %s\n' "$(date -u +%H:%M:%S)" "$*"; }
mkdir -p "$M/model" "$M/sets" "$M/out" "$M/npz"

# 1. The cut: landmarks only, batch 1.
if [ ! -f "$M/model/mesh_cut.onnx" ]; then
  log cut
  $PY "$TOOLS/cut_mesh.py" "$MESH" "$M/model/mesh_cut.onnx"
fi

# 2. Pictures (make_set.py's, as for YuNet), then crops as the eyes make them:
#    every face for calibration, the largest for the check (the eyes mesh one).
list() { local IFS=,; echo "$*"; }
if [ ! -f "$M/sets/heldout.txt" ]; then
  log "pictures and crops"
  CAL_BG=$(list $(printf "obj-%02d " $(seq 1 36)) $(printf "nolook-%02d " $(seq 1 10)))
  HO_BG=$(list $(printf "obj-%02d " $(seq 37 45)) $(printf "nolook-%02d " $(seq 11 13)))
  $PY "$TOOLS/make_set.py" --model "$YUNET" --faces "$FACES" --face-ids 1-330 \
    --backgrounds "$BGS" --bg-names "$CAL_BG" --count 300 --seed 20261204 --out "$M/sets/calib_pictures"
  $PY "$TOOLS/make_set.py" --model "$YUNET" --faces "$FACES" --face-ids 341-410 \
    --backgrounds "$BGS" --bg-names "$HO_BG" --count 150 --seed 4120613 --out "$M/sets/heldout_pictures"
  $PY "$TOOLS/make_mesh_set.py" --pictures "$M/sets/calib_pictures" --yunet "$YUNET" --faces all --out "$M/sets/calib"
  $PY "$TOOLS/make_mesh_set.py" --pictures "$M/sets/heldout_pictures" --yunet "$YUNET" --faces largest --out "$M/sets/heldout"
  for s in calib heldout; do
    ls "$M/sets/$s/bytes" | sed "s#^#/work/mesh/sets/$s/bytes/#" > "$M/sets/$s.txt"
  done
  rm -rf "$M/sets/calib_pictures/tensors" "$M/sets/heldout_pictures/tensors"
fi
CAL_N=$(wc -l < "$M/sets/calib.txt"); HO_N=$(wc -l < "$M/sets/heldout.txt")

# 3. Import.
if [ ! -f "$M/base/mesh.data" ]; then
  log import
  mkdir -p "$M/base"
  cp "$M/model/mesh_cut.onnx" "$M/base/mesh.onnx"
  $ACU "cd mesh/base && $PEG import onnx --model mesh.onnx --output-model mesh.json --output-data mesh.data > import.log 2>&1 && $PEG generate inputmeta --model mesh.json --input-meta-output generated_inputmeta.yml >> import.log 2>&1"
  grep -q "Error(0)" "$M/base/import.log"
fi
LID=$(sed -n 's/^ *- lid: *//p' "$M/base/generated_inputmeta.yml" | head -1)

# 4. Quantise, simulate in ACUITY, export: int16, and uint8 as the control,
#    each with a u8 interleaved pre-process node (the crop's bytes as the
#    eyes cut it, RGB, HWC; the node scales by 1/255 and makes the planes).
VARIANTS="i16:dynamic_fixed_point:int16:interleaved-u8 u8:asymmetric_affine:uint8:interleaved-u8"
for v in $VARIANTS; do
  IFS=: read -r label quantizer qtype mode <<< "$v"
  D=$M/$label
  mkdir -p "$D"
  cp -n "$M/base/mesh.json" "$M/base/mesh.data" "$D/"
  $PY "$TOOLS/make_inputmeta.py" "$mode" "$LID" /work/mesh/sets/calib.txt "$D/calib.yml" --mesh
  $PY "$TOOLS/make_inputmeta.py" "$mode" "$LID" /work/mesh/sets/heldout.txt "$D/heldout.yml" --mesh
  if [ ! -f "$D/mesh_$label.quantize" ]; then
    log "quantize $label ($CAL_N crops)"
    $ACU "cd mesh/$label && $PEG quantize --model mesh.json --model-data mesh.data --device CPU --with-input-meta calib.yml --rebuild --model-quantize mesh_$label.quantize --quantizer $quantizer --qtype $qtype --algorithm normal --batch-size 1 --iterations $CAL_N > quantize.log 2>&1"
    grep -q "Error(0)" "$D/quantize.log"
  fi
  if [ ! -d "$M/npz/acuity_$label" ]; then
    log "simulate $label in ACUITY ($HO_N crops)"
    $ACU "cd mesh/$label && rm -rf inf && $PEG inference --model mesh.json --model-data mesh.data --model-quantize mesh_$label.quantize --dtype quantized --device CPU --with-input-meta heldout.yml --postprocess dump_results --iterations $HO_N --batch-size 1 --output-dir inf > inference.log 2>&1"
    $PY "$TOOLS/acuity_run.py" "$D/inf" "$M/sets/heldout.txt" "$R" "$M/npz/acuity_$label" --outputs landmarks --input-scale 0.00392156862745098
    rm -rf "$D/inf"
  fi
  if [ ! -f "$D/wksp/mesh_${label}_nbg_unify/network_binary.nb" ]; then
    log "export $label for $TARGET"
    $ACU "cd mesh/$label && rm -rf wksp && $PEG export ovxlib --model mesh.json --model-data mesh.data --dtype quantized --model-quantize mesh_$label.quantize --target-ide-project linux64 --with-input-meta calib.yml --output-path wksp/mesh_$label/mesh_$label --save-fused-graph --pack-nbg-unify --optimize $TARGET --viv-sdk \$VIV_SDK > export.log 2>&1"
    grep -q "Error(0)" "$D/export.log"
    if grep -q -i "fatal\|segmentation" "$D/export.log"; then echo "export $label crashed" >&2; exit 1; fi
    test -s "$D/wksp/mesh_${label}_nbg_unify/network_binary.nb"
  fi
done

# 5. The .nb itself on Vivante's simulator, the crops' bytes in (HWC).
if [ ! -d "$M/sim_inputs" ]; then
  $PY "$TOOLS/nbg_io.py" prep "$M/sets/heldout.txt" "$R" "$M/sim_inputs" --hwc
fi
cp "$TOOLS/nbg_sim.sh" "$R/nbg_sim.sh"
for label in i16 u8; do
  if [ ! -d "$M/npz/nb_$label" ]; then
    log "simulate mesh_$label.nb ($HO_N crops)"
    rm -rf "$M/simruns/$label"
    $ACU "bash /work/nbg_sim.sh mesh/$label/wksp/mesh_${label}_nbg_unify /work/mesh/sim_inputs /work/mesh/simruns/$label $SIM_JOBS > /work/mesh/$label/nbsim.log 2>&1"
    $PY "$TOOLS/nbg_io.py" collect "$M/$label/wksp/mesh_${label}_nbg_unify/nbg_meta.json" "$M/simruns/$label" "$M/npz/nb_$label" --names landmarks
    rm -rf "$M/simruns/$label"
  fi
done

# 6. Compare with float on the crops' own floats.
log compare
$PY "$TOOLS/compare_mesh.py" --set "$M/sets/heldout" --onnx "$M/model/mesh_cut.onnx" \
  --run "int16 ACUITY sim=$M/npz/acuity_i16" --run "int16 .nb NPU sim=$M/npz/nb_i16" \
  --run "uint8 ACUITY sim=$M/npz/acuity_u8" --run "uint8 .nb NPU sim=$M/npz/nb_u8" \
  --out "$M/out/check_report.json" | tee "$M/out/check_report.md"

# 7. Deliverables.
for label in i16 u8; do
  W=$M/$label/wksp/mesh_${label}_nbg_unify
  name=face_mesh_v2_256_$([ $label = i16 ] && echo int16 || echo uint8)
  cp "$W/network_binary.nb" "$M/out/$name.nb"
  cp "$W/nbg_meta.json" "$M/out/$name.nbg_meta.json"
  $PY "$TOOLS/nbg_io.py" meta "$W/nbg_meta.json" "$M/out/$name.nb" "$M/out/$name.tensors.json" --mesh
  cp "$M/$label/mesh_$label.quantize" "$M/out/$name.quantize"
done
cp "$M/model/mesh_cut.onnx" "$M/out/face_mesh_v2_256_cut.onnx"
( cd "$M/out" && sha256sum *.nb *.onnx > SHA256SUMS )
log "done: $M/out"
ls -la "$M/out"
