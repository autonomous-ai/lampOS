#!/bin/bash
# MediaPipe's palm detector (192) or hand landmarks (224), cut by
# cut_hands.py, -> an A733 NPU network binary, int16 dynamic fixed point,
# simulated in ACUITY and on Vivante's NPU simulator on held-out inputs, as
# convert_mesh.sh does for the face mesh.
#
# Runs on the x86-64 host in its own work dir <HN> (made by
# run_remote_hands.sh: env.sh, acu.sh, <HN>/work mounted as /work), with the
# toolkit, venv and container convert_yunet.sh set up in <SN>.
#
# Usage: convert_hands.sh <HN> <label> palm|hand <cut.onnx> <sets dir with calib/ and heldout/>
# Results: <HN>/work/<label>/out/ and npz/. Delete <HN>/work/<label> to redo it.
set -euo pipefail
HN=$(cd "${1:?usage}" && pwd)
LABEL=${2:?label}
KIND=${3:?palm or hand}
CUT=$(realpath "${4:?cut onnx}")
SETS=$(realpath "${5:?sets dir}")
TOOLS=$(cd "$(dirname "$0")" && pwd)
TARGET=VIP9000NANODI_PID0X1000003B
SIM_JOBS=${SIM_JOBS:-4}
. "$HN/env.sh"
PY="$SN/venv/bin/python -I"
ACU="$HN/acu.sh"
PEG='python3 $ACUITY_PATH/pegasus.py'
R=$HN/work
M=$R/$LABEL
case $KIND in
  palm) SIDE=192 ;;
  hand) SIDE=224 ;;
  *) echo "palm or hand" >&2; exit 2 ;;
esac
# The outputs, in the cut graph's order.
NAMES=$($PY -c 'import onnx, sys; print(",".join(o.name for o in onnx.load(sys.argv[1]).graph.output))' "$CUT")
log() { printf '\n== %s %s %s\n' "$(date -u +%H:%M:%S)" "$LABEL" "$*"; }
mkdir -p "$M/sets" "$M/out" "$M/npz" "$R/tmp"

# 1. The inputs: ACUITY's float planes and the simulator's raw bytes.
for s in calib heldout; do
  if [ ! -f "$M/sets/$s.txt" ]; then
    $PY "$TOOLS/hands_npu_io.py" prep "$SETS/$s" "$M/sets/$s" "/work/$LABEL/sets/$s"
  fi
done
CAL_N=$(wc -l < "$M/sets/calib.txt"); HO_N=$(wc -l < "$M/sets/heldout.txt")

# 2. Import.
if [ ! -f "$M/base/model.data" ]; then
  log import
  mkdir -p "$M/base"
  cp "$CUT" "$M/base/model.onnx"
  $ACU "cd $LABEL/base && $PEG import onnx --model model.onnx --output-model model.json --output-data model.data > import.log 2>&1 && $PEG generate inputmeta --model model.json --input-meta-output generated_inputmeta.yml >> import.log 2>&1"
  grep -q "Error(0)" "$M/base/import.log"
fi
LID=$(sed -n 's/^ *- lid: *//p' "$M/base/generated_inputmeta.yml" | head -1)

# 3. Quantise (int16 dynamic fixed point), simulate in ACUITY, export, with
#    a u8 interleaved pre-process node (the crop's bytes, RGB, HWC; the node
#    scales by 1/255 and makes the planes).
D=$M/i16
mkdir -p "$D"
cp -n "$M/base/model.json" "$M/base/model.data" "$D/"
$PY "$TOOLS/make_inputmeta_hands.py" $SIDE "$LID" /work/$LABEL/sets/calib.txt "$D/calib.yml"
$PY "$TOOLS/make_inputmeta_hands.py" $SIDE "$LID" /work/$LABEL/sets/heldout.txt "$D/heldout.yml"
if [ ! -f "$D/model_i16.quantize" ]; then
  log "quantize int16 ($CAL_N inputs)"
  $ACU "cd $LABEL/i16 && $PEG quantize --model model.json --model-data model.data --device CPU --with-input-meta calib.yml --rebuild --model-quantize model_i16.quantize --quantizer dynamic_fixed_point --qtype int16 --algorithm normal --batch-size 1 --iterations $CAL_N > quantize.log 2>&1"
  grep -q "Error(0)" "$D/quantize.log"
fi
if [ ! -d "$M/npz/acuity_i16" ]; then
  log "simulate int16 in ACUITY ($HO_N inputs)"
  $ACU "cd $LABEL/i16 && rm -rf inf && $PEG inference --model model.json --model-data model.data --model-quantize model_i16.quantize --dtype quantized --device CPU --with-input-meta heldout.yml --postprocess dump_results --iterations $HO_N --batch-size 1 --output-dir inf > inference.log 2>&1"
  $PY "$TOOLS/acuity_run.py" "$D/inf" "$M/sets/heldout.txt" "$R" "$M/npz/acuity_i16" --outputs $NAMES --input-scale 0.00392156862745098
  rm -rf "$D/inf"
fi
W=$D/wksp/${LABEL}_i16_nbg_unify
if [ ! -f "$W/network_binary.nb" ]; then
  log "export int16 for $TARGET"
  $ACU "cd $LABEL/i16 && rm -rf wksp && $PEG export ovxlib --model model.json --model-data model.data --dtype quantized --model-quantize model_i16.quantize --target-ide-project linux64 --with-input-meta calib.yml --output-path wksp/${LABEL}_i16/${LABEL}_i16 --save-fused-graph --pack-nbg-unify --optimize $TARGET --viv-sdk \$VIV_SDK > export.log 2>&1"
  grep -q "Error(0)" "$D/export.log"
  if grep -q -i "fatal\|segmentation" "$D/export.log"; then echo "export crashed" >&2; exit 1; fi
  test -s "$W/network_binary.nb"
fi

# 4. The .nb itself on Vivante's simulator, the inputs' bytes in (HWC).
cp "$TOOLS/nbg_sim.sh" "$R/nbg_sim.sh"
if [ ! -d "$M/npz/nb_i16" ]; then
  log "simulate the .nb ($HO_N inputs, $SIM_JOBS at once)"
  rm -rf "$M/simruns"
  $ACU "bash /work/nbg_sim.sh $LABEL/i16/wksp/${LABEL}_i16_nbg_unify /work/$LABEL/sets/heldout/dat /work/$LABEL/simruns $SIM_JOBS > /work/$LABEL/i16/nbsim.log 2>&1"
  $PY "$TOOLS/nbg_io.py" collect "$W/nbg_meta.json" "$M/simruns" "$M/npz/nb_i16" --names $NAMES
  rm -rf "$M/simruns"
fi

# 5. Deliverables (the comparison with float runs on the Mac, compare_hands.py).
cp "$W/network_binary.nb" "$M/out/$LABEL.nb"
cp "$W/nbg_meta.json" "$M/out/$LABEL.nbg_meta.json"
cp "$D/model_i16.quantize" "$M/out/$LABEL.quantize"
$PY "$TOOLS/hands_npu_io.py" meta $KIND "$W/nbg_meta.json" "$M/out/$LABEL.nb" "$M/out/$LABEL.tensors.json"
log "done: $M/out"
ls -la "$M/out"
