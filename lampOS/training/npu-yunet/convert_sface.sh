#!/bin/bash
# SFace (the eyes' --recogniser) -> A733 NPU network binary, int16 dynamic
# fixed point, its input the aligned face's u8 planes. The same host,
# toolkit and rules as convert_yunet.sh, which must have run first in <SN>
# (it makes env.sh, acu.sh, the venv and the container).
#
# The crops come made (make_print_sets.sh on the Mac, by the eyes' own
# alignment, from generated faces only): <sets>/calib/bytes/*.npy and
# <sets>/heldout/bytes/*.npy, float32 [1, 3, 112, 112], whole numbers 0..255.
#
# INPUT=i16 instead: the raw-input cut (cut_sface.py --raw-input) and no
# pre-process node, so the crop's fractions reach the network: ACUITY leaves
# that input float16 (the model's Sub after it is its first int16 layer),
# and the .nb is named _f16in (u8 bytes round them, and that rounding alone
# moves SFace's likeness by up to 0.04 on hard crops); its crops are
# <sets>/<set>/float/*.npy, unrounded.
#
# Usage: [INPUT=u8|i16] convert_sface.sh <SN> <cut .onnx> <sets dir>
# Results: <SN>/work/run/sface/out/, and the held-out crops' outputs from
# ACUITY's simulation and Vivante's simulator in <SN>/work/run/sface/npz/.
set -euo pipefail
SN=$(cd "${1:?usage}" && pwd)
CUT=$(realpath "${2:?sface_cut.onnx}")
SETS=$(cd "${3:?sets dir}" && pwd)
TOOLS=$(cd "$(dirname "$0")" && pwd)
TARGET=VIP9000NANODI_PID0X1000003B
SIM_JOBS=${SIM_JOBS:-8}
. "$SN/env.sh"
PY="$SN/venv/bin/python -I"
ACU="$SN/acu.sh"
PEG='python3 $ACUITY_PATH/pegasus.py'
R=$SN/work/run
M=$R/sface
log() { printf '\n== %s %s\n' "$(date -u +%H:%M:%S)" "$*"; }
mkdir -p "$M/sets" "$M/out" "$M/npz" "$M/base"

INPUT=${INPUT:-u8}
if [ "$INPUT" = i16 ]; then
  label=i16in; kind=float; base=base_raw; mode=plain; meta=--sface-raw; scale=1; mean=0
else
  label=i16; kind=bytes; base=base; mode=planar-u8; meta=--sface; scale=0.0078125; mean=127.5
fi
mkdir -p "$M/$base"

# 1. The crops' lists, as the container sees them.
for s in calib heldout; do
  if [ ! -f "$M/sets/${s}_$kind.txt" ]; then
    rm -rf "$M/sets/$s/$kind" && mkdir -p "$M/sets/$s" && cp -r "$SETS/$s/$kind" "$M/sets/$s/$kind"
    ls "$M/sets/$s/$kind" | sed "s#^#/work/sface/sets/$s/$kind/#" > "$M/sets/${s}_$kind.txt"
  fi
done
CAL_N=$(wc -l < "$M/sets/calib_$kind.txt"); HO_N=$(wc -l < "$M/sets/heldout_$kind.txt")

# 2. Import.
if [ ! -f "$M/$base/sface.data" ]; then
  log "import ($base)"
  cp "$CUT" "$M/$base/sface.onnx"
  $ACU "cd sface/$base && $PEG import onnx --model sface.onnx --output-model sface.json --output-data sface.data > import.log 2>&1 && $PEG generate inputmeta --model sface.json --input-meta-output generated_inputmeta.yml >> import.log 2>&1"
  grep -q "Error(0)" "$M/$base/import.log"
fi
LID=$(sed -n 's/^ *- lid: *//p' "$M/$base/generated_inputmeta.yml" | head -1)

# 3. Quantise int16, simulate in ACUITY, export. INPUT=u8: with a u8 planar
#    pre-process node, the aligned crop's planes as bytes, the node doing
#    the model's own (x - 127.5) / 128. INPUT=i16: no node, the input int16.
D=$M/$label
mkdir -p "$D"
cp -n "$M/$base/sface.json" "$M/$base/sface.data" "$D/"
$PY "$TOOLS/make_inputmeta.py" $mode "$LID" /work/sface/sets/calib_$kind.txt "$D/calib.yml" $meta
$PY "$TOOLS/make_inputmeta.py" $mode "$LID" /work/sface/sets/heldout_$kind.txt "$D/heldout.yml" $meta
if [ ! -f "$D/sface_$label.quantize" ]; then
  log "quantize $label ($CAL_N crops)"
  $ACU "cd sface/$label && $PEG quantize --model sface.json --model-data sface.data --device CPU --with-input-meta calib.yml --rebuild --model-quantize sface_$label.quantize --quantizer dynamic_fixed_point --qtype int16 --algorithm normal --batch-size 1 --iterations $CAL_N > quantize.log 2>&1"
  grep -q "Error(0)" "$D/quantize.log"
fi
if [ ! -d "$M/npz/acuity_$label" ]; then
  log "simulate $label in ACUITY ($HO_N crops)"
  $ACU "cd sface/$label && rm -rf inf && $PEG inference --model sface.json --model-data sface.data --model-quantize sface_$label.quantize --dtype quantized --device CPU --with-input-meta heldout.yml --postprocess dump_results --iterations $HO_N --batch-size 1 --output-dir inf > inference.log 2>&1"
  OUT_NAME=$(ls "$D/inf" | sed -n 's/^iter_0_attach_\(.*\)_out0_[0-9]*_out0_.*\.tensor$/\1/p' | grep -v qnt | head -1)
  echo "output: $OUT_NAME"
  $PY "$TOOLS/acuity_run.py" "$D/inf" "$M/sets/heldout_$kind.txt" "$R" "$M/npz/acuity_$label" --outputs "$OUT_NAME" --input-scale $scale --input-mean $mean
  echo "$OUT_NAME" > "$M/npz/output_name.txt"
  rm -rf "$D/inf"
fi
if [ ! -f "$D/wksp/sface_${label}_nbg_unify/network_binary.nb" ]; then
  log "export $label for $TARGET"
  $ACU "cd sface/$label && rm -rf wksp && $PEG export ovxlib --model sface.json --model-data sface.data --dtype quantized --model-quantize sface_$label.quantize --target-ide-project linux64 --with-input-meta calib.yml --output-path wksp/sface_$label/sface_$label --save-fused-graph --pack-nbg-unify --optimize $TARGET --viv-sdk \$VIV_SDK > export.log 2>&1"
  grep -q "Error(0)" "$D/export.log"
  if grep -q -i "fatal\|segmentation" "$D/export.log"; then echo "export crashed" >&2; exit 1; fi
  test -s "$D/wksp/sface_${label}_nbg_unify/network_binary.nb"
fi

# 4. The .nb itself on Vivante's simulator, the crops in as its input takes
#    them (planar u8 bytes, or int16 at the .nb's own input fl).
#    SIM_LIMIT=N runs only the first N (ACUITY's own simulation has them all).
if [ ! -d "$M/sim_inputs_$label" ]; then
  head -n "${SIM_LIMIT:-1000000}" "$M/sets/heldout_$kind.txt" > "$M/sets/sim_$kind.txt"
  if [ "$INPUT" = i16 ]; then
    # ACUITY leaves this input unquantised, float16: the Sub after it is the
    # first int16 layer. An int16 input (fl) is taken too, should a later
    # export give one.
    IN_KIND=$($PY -c "import json,sys; m=json.load(open(sys.argv[1])); p=list(m['Inputs'].values())[0]; print(p['quantize']['fl'] if 'quantize' in p else p['dtype'])" "$D/wksp/sface_${label}_nbg_unify/nbg_meta.json")
    echo "input: $IN_KIND"
    if [ "$IN_KIND" = float16 ]; then
      $PY "$TOOLS/nbg_io.py" prep "$M/sets/sim_$kind.txt" "$R" "$M/sim_inputs_$label" --f16
    else
      $PY "$TOOLS/nbg_io.py" prep "$M/sets/sim_$kind.txt" "$R" "$M/sim_inputs_$label" --i16 "$IN_KIND"
    fi
  else
    $PY "$TOOLS/nbg_io.py" prep "$M/sets/sim_$kind.txt" "$R" "$M/sim_inputs_$label"
  fi
fi
cp "$TOOLS/nbg_sim.sh" "$R/nbg_sim.sh"
if [ ! -d "$M/npz/nb_$label" ]; then
  log "simulate sface_$label.nb ($HO_N crops)"
  rm -rf "$M/simruns/$label"
  $ACU "bash /work/nbg_sim.sh sface/$label/wksp/sface_${label}_nbg_unify /work/sface/sim_inputs_$label /work/sface/simruns/$label $SIM_JOBS > /work/sface/$label/nbsim.log 2>&1"
  $PY "$TOOLS/nbg_io.py" collect "$D/wksp/sface_${label}_nbg_unify/nbg_meta.json" "$M/simruns/$label" "$M/npz/nb_$label" --names "$(cat "$M/npz/output_name.txt")"
  rm -rf "$M/simruns/$label"
fi

# 5. Deliverables.
W=$D/wksp/sface_${label}_nbg_unify
if [ "$INPUT" = i16 ]; then
  IN_DTYPE=$($PY -c "import json,sys; m=json.load(open(sys.argv[1])); print(list(m['Inputs'].values())[0].get('dtype', 'int16'))" "$W/nbg_meta.json")
  name=face_recognition_sface_112_int16_$([ "$IN_DTYPE" = float16 ] && echo f16in || echo i16in)
else
  name=face_recognition_sface_112_int16
fi
cp "$W/network_binary.nb" "$M/out/$name.nb"
cp "$W/nbg_meta.json" "$M/out/$name.nbg_meta.json"
$PY "$TOOLS/nbg_io.py" meta "$W/nbg_meta.json" "$M/out/$name.nb" "$M/out/$name.tensors.json" --sface
cp "$D/sface_$label.quantize" "$M/out/$name.quantize"
cp "$M/$base/sface.onnx" "$M/out/face_recognition_sface_112_cut$([ "$INPUT" = i16 ] && echo _raw).onnx"
( cd "$M/out" && sha256sum *.nb *.onnx > SHA256SUMS )
log "done: $M/out"
ls -la "$M/out"
