#!/bin/bash
# Light-ASD's encoders -> A733 NPU network binaries, int16 dynamic fixed point, no pre-process node (float input).
# The same host, container and rules as convert_sface.sh (convert_yunet.sh must have made <SN>). Inputs are synthetic
# only (generated talkers' crops, macOS voices' MFCCs); asd_npu_sets.py makes them on the Mac.
#
# Usage: convert_asd.sh <SN> <in dir with asd_visual_2d.onnx, asd_audio.onnx, asd_visual_conv3d.onnx, sets/>
# Results: <SN>/work/run/asd/out/
set -euo pipefail
SN=$(cd "${1:?usage}" && pwd); IN=$(cd "${2:?in dir}" && pwd)
TOOLS=$(cd "$(dirname "$0")" && pwd)
TARGET=VIP9000NANODI_PID0X1000003B
. "$SN/env.sh"
PY="$SN/venv/bin/python -I"
ACU="$SN/acu.sh"
PEG='python3 $ACUITY_PATH/pegasus.py'
R=$SN/work/run; M=$R/asd
log() { printf '\n== %s %s\n' "$(date -u +%H:%M:%S)" "$*"; }
mkdir -p "$M/out"
rm -rf "$M/sets" && cp -r "$IN/sets" "$M/sets" && find "$M/sets" -name "._*" -delete
for s in calib heldout; do for k in vis visb1 aud; do
  ls "$M/sets/$s/$k" | sed "s#^#/work/asd/sets/$s/$k/#" > "$M/sets/${s}_$k.txt"
done; done

meta() {  # lid dataset out shape...
  local lid=$1 ds=$2 out=$3; shift 3
  { printf '# !!!This file disallow TABs!!!\ninput_meta:\n  databases:\n  - path: %s\n    type: TEXT\n    ports:\n    - lid: %s\n      category: undefined\n      dtype: float32\n      sparse: false\n      tensor_name:\n      layout: nchw\n      shape:\n' "$ds" "$lid"
    for d in "$@"; do printf '      - %s\n' "$d"; done
    printf '      fitting: scale\n      preprocess:\n        reverse_channel: false\n        mean:\n        - 0\n        scale:\n        - 1.0\n        preproc_node_params:\n          add_preproc_node: false\n          preproc_type: TENSOR\n      redirect_to_output: false\n'; } > "$out"
}

one() {  # name onnx kind shape...
  local name=$1 onnx=$2 kind=$3; shift 3
  local D=$M/$name; mkdir -p "$D"
  if [ ! -f "$D/$name.data" ]; then
    log "import $name"
    cp "$IN/$onnx" "$D/$name.onnx"
    $ACU "cd asd/$name && $PEG import onnx --model $name.onnx --output-model $name.json --output-data $name.data > import.log 2>&1 && $PEG generate inputmeta --model $name.json --input-meta-output generated_inputmeta.yml >> import.log 2>&1" || true
    if ! grep -q "Error(0)" "$D/import.log"; then echo "IMPORT FAILED: $name"; grep -iE 'error|not support|unsupport' "$D/import.log" | tail -8; return 1; fi
  fi
  local LID; LID=$(sed -n 's/^ *- lid: *//p' "$D/generated_inputmeta.yml" | head -1)
  local CAL_N HO_N; CAL_N=$(wc -l < "$M/sets/calib_$kind.txt"); HO_N=$(wc -l < "$M/sets/heldout_$kind.txt")
  meta "$LID" /work/asd/sets/calib_$kind.txt "$D/calib.yml" "$@"
  meta "$LID" /work/asd/sets/heldout_$kind.txt "$D/heldout.yml" "$@"
  if [ ! -f "$D/$name.quantize" ]; then
    log "quantize $name ($CAL_N)"
    $ACU "cd asd/$name && $PEG quantize --model $name.json --model-data $name.data --device CPU --with-input-meta calib.yml --rebuild --model-quantize $name.quantize --quantizer dynamic_fixed_point --qtype int16 --algorithm normal --batch-size 1 --iterations $CAL_N > quantize.log 2>&1" || true
    grep -q "Error(0)" "$D/quantize.log" || { echo "QUANTIZE FAILED: $name"; grep -iE 'error' "$D/quantize.log" | tail -8; return 1; }
  fi
  if [ ! -f "$D/float_done" ]; then
    log "simulate $name float and int16 ($HO_N)"
    $ACU "cd asd/$name && rm -rf infq inff && $PEG inference --model $name.json --model-data $name.data --model-quantize $name.quantize --dtype quantized --device CPU --with-input-meta heldout.yml --postprocess dump_results --iterations $HO_N --batch-size 1 --output-dir infq > infq.log 2>&1 && $PEG inference --model $name.json --model-data $name.data --dtype float32 --device CPU --with-input-meta heldout.yml --postprocess dump_results --iterations $HO_N --batch-size 1 --output-dir inff > inff.log 2>&1" || true
    touch "$D/float_done"
  fi
  if [ ! -f "$D/wksp/${name}_nbg_unify/network_binary.nb" ]; then
    log "export $name for $TARGET"
    $ACU "cd asd/$name && rm -rf wksp && $PEG export ovxlib --model $name.json --model-data $name.data --dtype quantized --model-quantize $name.quantize --target-ide-project linux64 --with-input-meta calib.yml --output-path wksp/$name/$name --save-fused-graph --pack-nbg-unify --optimize $TARGET --viv-sdk \$VIV_SDK > export.log 2>&1" || true
    test -s "$D/wksp/${name}_nbg_unify/network_binary.nb" || { echo "EXPORT FAILED: $name"; grep -iE 'error|fatal' "$D/export.log" | tail -8; return 1; }
  fi
  cp "$D/wksp/${name}_nbg_unify/network_binary.nb" "$M/out/${name}_int16.nb"
  cp "$D/wksp/${name}_nbg_unify/nbg_meta.json" "$M/out/${name}_int16.nbg_meta.json"
  cp "$D/$name.quantize" "$M/out/"
  ls -la "$M/out/${name}_int16.nb"
}

one asd_visual_b1 asd_visual_b1.onnx visb1 1 25 112 112 || echo "visual b1: no"
one asd_visual_2d asd_visual_2d.onnx vis 25 1 112 112 || echo "visual 2d (batch T): no"
one asd_audio asd_audio.onnx aud 1 1 13 100 || echo "audio: no"
one asd_visual_conv3d asd_visual_conv3d.onnx vis 1 1 25 112 112 || echo "visual conv3d: no (the 2D rewrite is the one to use)"
( cd "$M/out" && sha256sum *.nb > SHA256SUMS 2>/dev/null || true )
log "done"; ls -la "$M/out"
