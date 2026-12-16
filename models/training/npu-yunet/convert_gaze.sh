#!/bin/bash
# ptgaze's ETH-XGaze ResNet-18 (lamp-npu's `gaze`, #10529; CC BY-NC-SA 4.0, licences set aside by the owner on 16 Dec) -> A733
# NPU network binaries, uint8 asymmetric affine (the one pinned: about 3x faster on the lamp, gaze/README.md) and int16
# dynamic fixed point (the control), each with
# a u8 interleaved RGB pre-process node doing the model's ImageNet mean and std, so the .nb takes the normalised
# 224x224 patch's bytes as lamp_eyes::gaze::patch cuts it. The same host, container and rules as convert_sface.sh
# (convert_yunet.sh made <SN>). The ONNX is the safetensors of hysts/ptgaze-eth-xgaze-resnet18 (Hugging Face, MIT)
# in timm's resnet18 with a 2-unit head, exported at opset 13, 1x3x224x224 (gaze/README.md). Inputs are generated
# faces only (make_gaze_sets.py on the Mac): <sets>/calib/bytes/*.npy and <sets>/heldout/bytes/*.npy, float32
# [1, 3, 224, 224], whole numbers 0..255.
#
# Usage: convert_gaze.sh <SN> <xgaze_resnet18.onnx> <sets dir>
# Results: <SN>/work/run/gaze/out/ (.nb, nbg_meta.json, .quantize) and each type's ACUITY simulation of the held-out
# patches in <SN>/work/run/gaze/sim_<type>.tsv (name, pitch, yaw).
set -euo pipefail
SN=$(cd "${1:?usage}" && pwd)
ONNX=$(realpath "${2:?onnx}")
SETS=$(cd "${3:?sets dir}" && pwd)
TARGET=VIP9000NANODI_PID0X1000003B
. "$SN/env.sh"
PY="$SN/venv/bin/python -I"
ACU="$SN/acu.sh"
PEG='python3 $ACUITY_PATH/pegasus.py'
R=$SN/work/run
M=$R/gaze
log() { printf '\n== %s %s\n' "$(date -u +%H:%M:%S)" "$*"; }
mkdir -p "$M/sets" "$M/out" "$M/base"

for s in calib heldout; do
  if [ ! -f "$M/sets/$s.txt" ]; then
    rm -rf "$M/sets/$s" && mkdir -p "$M/sets/$s" && cp -r "$SETS/$s/bytes" "$M/sets/$s/bytes"
    ls "$M/sets/$s/bytes" | sed "s#^#/work/gaze/sets/$s/bytes/#" > "$M/sets/$s.txt"
  fi
done
CAL_N=$(wc -l < "$M/sets/calib.txt"); HO_N=$(wc -l < "$M/sets/heldout.txt")

if [ ! -f "$M/base/gaze.data" ]; then
  log "import"
  cp "$ONNX" "$M/base/gaze.onnx"
  $ACU "cd gaze/base && $PEG import onnx --model gaze.onnx --output-model gaze.json --output-data gaze.data > import.log 2>&1 && $PEG generate inputmeta --model gaze.json --input-meta-output generated_inputmeta.yml >> import.log 2>&1"
  grep -q "Error(0)" "$M/base/import.log"
fi
LID=$(sed -n 's/^ *- lid: *//p' "$M/base/generated_inputmeta.yml" | head -1)

meta() {  # dataset out: the patch's bytes, R, G, B interleaved, mean and std per channel
  cat > "$2" <<EOF
# !!!This file disallow TABs!!!
input_meta:
  databases:
  - path: $1
    type: TEXT
    ports:
    - lid: $LID
      category: image
      dtype: float32
      sparse: false
      tensor_name:
      layout: nchw
      shape:
      - 1
      - 3
      - 224
      - 224
      fitting: scale
      preprocess:
        reverse_channel: false
        mean:
        - 123.675
        - 116.28
        - 103.53
        scale:
        - 0.0171248
        - 0.0175070
        - 0.0174292
        preproc_node_params:
          add_preproc_node: true
          preproc_type: IMAGE_RGB
          preproc_dtype_converter:
            quantizer: asymmetric_affine
            qtype: uint8
            scale: 1.0
            zero_point: 0
          preproc_image_size:
          - 224
          - 224
          preproc_crop:
            enable_preproc_crop: false
            crop_rect:
            - 0
            - 0
            - 224
            - 224
          preproc_perm:
          - 0
          - 1
          - 2
          - 3
      redirect_to_output: false
EOF
}

for T in i16 u8; do
  D=$M/$T
  mkdir -p "$D"
  cp -n "$M/base/gaze.json" "$M/base/gaze.data" "$D/"
  meta /work/gaze/sets/calib.txt "$D/calib.yml"
  meta /work/gaze/sets/heldout.txt "$D/heldout.yml"
  if [ "$T" = i16 ]; then Q="--quantizer dynamic_fixed_point --qtype int16"; else Q="--quantizer asymmetric_affine --qtype uint8"; fi
  if [ ! -f "$D/gaze_$T.quantize" ]; then
    log "quantize $T ($CAL_N patches)"
    $ACU "cd gaze/$T && $PEG quantize --model gaze.json --model-data gaze.data --device CPU --with-input-meta calib.yml --rebuild --model-quantize gaze_$T.quantize $Q --algorithm normal --batch-size 1 --iterations $CAL_N > quantize.log 2>&1"
    grep -q "Error(0)" "$D/quantize.log"
  fi
  if [ ! -f "$M/sim_$T.tsv" ]; then
    log "simulate $T in ACUITY ($HO_N patches)"
    $ACU "cd gaze/$T && rm -rf inf && $PEG inference --model gaze.json --model-data gaze.data --model-quantize gaze_$T.quantize --dtype quantized --device CPU --with-input-meta heldout.yml --postprocess dump_results --iterations $HO_N --batch-size 1 --output-dir inf > inference.log 2>&1"
    $PY - "$D/inf" "$M/sets/heldout.txt" "$M/sim_$T.tsv" <<'P'
import glob, os, re, sys
import numpy as np
inf, names, out = sys.argv[1:4]
names = [os.path.basename(l.strip()) for l in open(names)]
rows = []
for i, name in enumerate(names):
    outs = [p for p in glob.glob(os.path.join(inf, f"iter_{i}_*.tensor")) if "_input_" not in p and "qnt" not in p]
    outs = [p for p in outs if re.search(r"_out0_1_2\.tensor$", p)]
    if len(outs) != 1:
        sys.exit(f"iteration {i}: {len(outs)} outputs of shape 1x2")
    v = np.fromfile(outs[0], dtype=np.float32, sep=" ")
    rows.append(f"{name}\t{v[0]}\t{v[1]}\n")
open(out, "w").writelines(rows)
print(len(rows), "simulated")
P
    rm -rf "$D/inf"
  fi
  if [ ! -f "$D/wksp/gaze_${T}_nbg_unify/network_binary.nb" ]; then
    log "export $T for $TARGET"
    $ACU "cd gaze/$T && rm -rf wksp && $PEG export ovxlib --model gaze.json --model-data gaze.data --dtype quantized --model-quantize gaze_$T.quantize --target-ide-project linux64 --with-input-meta calib.yml --output-path wksp/gaze_$T/gaze_$T --save-fused-graph --pack-nbg-unify --optimize $TARGET --viv-sdk \$VIV_SDK > export.log 2>&1"
    grep -q "Error(0)" "$D/export.log"
    test -s "$D/wksp/gaze_${T}_nbg_unify/network_binary.nb"
  fi
  W=$D/wksp/gaze_${T}_nbg_unify
  name=xgaze_resnet18_224_$([ "$T" = i16 ] && echo int16 || echo uint8)
  cp "$W/network_binary.nb" "$M/out/$name.nb"
  cp "$W/nbg_meta.json" "$M/out/$name.nbg_meta.json"
  cp "$D/gaze_$T.quantize" "$M/out/$name.quantize"
done
( cd "$M/out" && sha256sum *.nb > SHA256SUMS )
log "done: $M/out"
ls -la "$M/out"
