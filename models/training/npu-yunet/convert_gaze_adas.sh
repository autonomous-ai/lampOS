#!/bin/bash
# Intel's gaze-estimation-adas-0002 (Open Model Zoo, Apache-2.0; gaze-adas/README.md) -> A733 NPU network binaries,
# target VIP9000NANODI_PID0X1000003B, each graph as uint8 asymmetric affine and as int16 dynamic fixed point. The
# graphs come from gaze_adas_onnx.py (Intel ships IR only; that script rebuilds it as ONNX and cuts these):
#   one   gaze_adas_one.onnx, the whole network on ONE input `eyes_head` [1, 3, 60, 121]: the two 60x60 eye squares
#         side by side in columns 0-119 and the head's yaw, pitch and roll as bytes (whole degrees + 128) in column
#         120's top row, B, G, R planes through a pass-through pre-process node -> gaze_vector [1, 3, 1, 1]. Nothing
#         on the CPU; the one pinned (int16).
#   eyes  gaze_adas_eyes.onnx, ONE input [1, 3, 60, 120]: the left and right 60x60 eye squares side by side, B, G, R
#         planes, as bytes through a pass-through pre-process node (IMAGE_RGB888_PLANAR, mean 0, scale 1, no channel
#         swap) -> eye_features [1, 512, 1, 1]. The head angles and the three small fully connected layers (0.19
#         MMAC) run on the CPU from gaze_adas_tail.npz.
#   3in   gaze_adas_3in.onnx, the whole network, THREE inputs: left_eye_image and right_eye_image [1, 3, 60, 60] (each
#         through its own pass-through u8 planar pre-process node) and head_pose_angles [1, 3, 1, 1] float (degrees;
#         no pre-process node, so ACUITY picks its type: read it in the .nbg_meta.json) -> gaze_vector [1, 3, 1, 1].
#         Needs a vip.rs that takes three inputs.
# ACUITY's ONNX import takes them: they hold only Conv, Add, Mul, Relu, Concat and Slice; the
# IR's Reshape/Unsqueeze/StridedSlice/Squeeze detour around the head angles is cut out (gaze_adas_onnx.py).
# The same host, container and rules as convert_sface.sh (convert_yunet.sh made <SN>). Inputs are generated faces
# only (make_gaze_adas_sets.py, then make_gaze_adas_one_set.py, on the Mac):
# <sets>/{calib,heldout}/{left,right,head,eyes,one}/*.npy, float32, the eye planes in whole numbers 0..255, with
# samples_one.txt / samples_3in.txt / samples_eyes.txt listing them (one sample per line; a multi-input sample lists
# its files on one line, separated by spaces, in the input meta's port order).
#
# Usage: [VARIANTS="one eyes 3in"] [TYPES="u8 i16"] [WORK=gaze_adas] convert_gaze_adas.sh <SN> <onnx dir> <sets dir>
#   <onnx dir>: gaze_adas_onnx.py's output (gaze_adas_one.onnx, gaze_adas_eyes.onnx, gaze_adas_3in.onnx,
#   gaze_adas_tail.npz); each variant asked needs its graph there
# Results: <SN>/work/run/$WORK/out/ (gaze_adas/out/ by default): per variant and type the .nb, its .nbg_meta.json and .quantize, the
# simulation's check against the float model (<variant>_<type>_compare.txt, from compare_gaze_adas.py), SHA256SUMS,
# and gaze_adas_tail.npz (the CPU tail the eyes .nb needs).
set -euo pipefail
SN=$(cd "${1:?usage}" && pwd)
IN=$(cd "${2:?onnx dir}" && pwd)
SETS=$(cd "${3:?sets dir}" && pwd)
TOOLS=$(cd "$(dirname "$0")" && pwd)
TARGET=VIP9000NANODI_PID0X1000003B
VARIANTS=${VARIANTS:-"one eyes 3in"}
TYPES=${TYPES:-"u8 i16"}
. "$SN/env.sh"
PY="$SN/venv/bin/python -I"
ACU="$SN/acu.sh"
PEG='python3 $ACUITY_PATH/pegasus.py'
R=$SN/work/run
# WORK names the work folder under work/run (gaze_adas unless set): one per set of crops, so a run on new sets never
# reuses another's quantisation.
W=${WORK:-gaze_adas}
M=$R/$W
log() { printf '\n== %s %s\n' "$(date -u +%H:%M:%S)" "$*"; }
mkdir -p "$M/out"
for V in $VARIANTS; do test -s "$IN/gaze_adas_$V.onnx" || { echo "missing $IN/gaze_adas_$V.onnx"; exit 1; }; done
test -s "$IN/gaze_adas_tail.npz" || { echo "missing $IN/gaze_adas_tail.npz"; exit 1; }

if [ ! -f "$M/sets/copied" ]; then
  rm -rf "$M/sets" && mkdir -p "$M/sets"
  cp -r "$SETS/calib" "$SETS/heldout" "$M/sets/"
  find "$M/sets" -name "._*" -delete
  touch "$M/sets/copied"
fi
cp "$IN/gaze_adas_tail.npz" "$M/out/"

image_port() {  # lid width: B, G, R planes as bytes, kept as they are (mean 0, scale 1, no swap)
  cat <<EOF
    - lid: $1
      category: image
      dtype: float32
      sparse: false
      tensor_name:
      layout: nchw
      shape:
      - 1
      - 3
      - 60
      - $2
      fitting: scale
      preprocess:
        reverse_channel: false
        mean:
        - 0
        - 0
        - 0
        scale:
        - 1.0
        - 1.0
        - 1.0
        preproc_node_params:
          add_preproc_node: true
          preproc_type: IMAGE_RGB888_PLANAR
          preproc_dtype_converter:
            quantizer: asymmetric_affine
            qtype: uint8
            scale: 1.0
            zero_point: 0
          preproc_image_size:
          - $2
          - 60
          preproc_crop:
            enable_preproc_crop: false
            crop_rect:
            - 0
            - 0
            - $2
            - 60
          preproc_perm:
          - 0
          - 1
          - 2
          - 3
      redirect_to_output: false
EOF
}

angle_port() {  # lid: the head's yaw, pitch and roll in degrees, [1, 3, 1, 1] float, no pre-process node
  cat <<EOF
    - lid: $1
      category: undefined
      dtype: float32
      sparse: false
      tensor_name:
      layout: nchw
      shape:
      - 1
      - 3
      - 1
      - 1
      fitting: scale
      preprocess:
        reverse_channel: false
        mean:
        - 0
        scale:
        - 1.0
        preproc_node_params:
          add_preproc_node: false
          preproc_type: TENSOR
      redirect_to_output: false
EOF
}

port_of() {  # lid -> the column of samples_<variant>.txt it reads (eyes/left 1, right 2, head 3)
  case "$1" in
    eyes_head*) echo 1 ;;
    eyes_*|eyes) echo 1 ;;
    left_eye_image*) echo 1 ;;
    right_eye_image*) echo 2 ;;
    head_pose_angles*) echo 3 ;;
    *) echo "unknown input $1 (see generated_inputmeta.yml)" >&2; return 1 ;;
  esac
}

meta() {  # lids dataset out
  local lids=$1 ds=$2 out=$3 lid
  { printf '# !!!This file disallow TABs!!!\ninput_meta:\n  databases:\n  - path: %s\n    type: TEXT\n    ports:\n' "$ds"
    for lid in $lids; do
      case "$lid" in
        eyes_head*) image_port "$lid" 121 ;;
        eyes*) image_port "$lid" 120 ;;
        left_eye_image*|right_eye_image*) image_port "$lid" 60 ;;
        head_pose_angles*) angle_port "$lid" ;;
      esac
    done; } > "$out"
}

one() {  # variant: import, then per type quantise, simulate the held-out inputs, compare, export
  local V=$1 N=gaze_adas_$1 B=$M/$1/base T D Q LIDS COLS lid CAL_N HO_N name
  mkdir -p "$B"
  if [ ! -f "$B/$N.data" ]; then
    log "import $V"
    cp "$IN/$N.onnx" "$B/$N.onnx"
    $ACU "cd $W/$V/base && $PEG import onnx --model $N.onnx --output-model $N.json --output-data $N.data > import.log 2>&1 && $PEG generate inputmeta --model $N.json --input-meta-output generated_inputmeta.yml >> import.log 2>&1" || true
    if ! grep -q "Error(0)" "$B/import.log"; then echo "IMPORT FAILED: $V"; grep -iE 'error|not support|unsupport' "$B/import.log" | tail -8; return 1; fi
  fi
  LIDS=$(sed -n 's/^ *- lid: *//p' "$B/generated_inputmeta.yml")
  COLS=""
  for lid in $LIDS; do COLS="$COLS $(port_of "$lid")" || return 1; done
  echo "$V ports: $(echo $LIDS) (sample columns$COLS)"
  for s in calib heldout; do
    awk -v cols="$COLS" -v pre="/work/$W/sets/$s/" 'BEGIN { n = split(cols, c, " ") }
      { l = ""; for (i = 1; i <= n; i++) l = l (i > 1 ? " " : "") pre $(c[i]); print l }' \
      "$M/sets/$s/samples_$V.txt" > "$M/$V/$s.txt"
  done
  CAL_N=$(wc -l < "$M/$V/calib.txt"); HO_N=$(wc -l < "$M/$V/heldout.txt")
  for T in $TYPES; do
    D=$M/$V/$T
    mkdir -p "$D"
    cp -n "$B/$N.json" "$B/$N.data" "$D/" || true
    meta "$LIDS" "/work/$W/$V/calib.txt" "$D/calib.yml"
    meta "$LIDS" "/work/$W/$V/heldout.txt" "$D/heldout.yml"
    if [ "$T" = i16 ]; then Q="--quantizer dynamic_fixed_point --qtype int16"; else Q="--quantizer asymmetric_affine --qtype uint8"; fi
    if [ ! -f "$D/${N}_$T.quantize" ]; then
      log "quantize $V $T ($CAL_N samples)"
      $ACU "cd $W/$V/$T && $PEG quantize --model $N.json --model-data $N.data --device CPU --with-input-meta calib.yml --rebuild --model-quantize ${N}_$T.quantize $Q --algorithm normal --batch-size 1 --iterations $CAL_N > quantize.log 2>&1" || true
      grep -q "Error(0)" "$D/quantize.log" || { echo "QUANTIZE FAILED: $V $T"; grep -iE 'error' "$D/quantize.log" | tail -8; return 1; }
    fi
    if [ ! -f "$M/${V}_${T}_sim.npy" ]; then
      log "simulate $V $T in ACUITY ($HO_N held-out samples)"
      $ACU "cd $W/$V/$T && rm -rf inf && $PEG inference --model $N.json --model-data $N.data --model-quantize ${N}_$T.quantize --dtype quantized --device CPU --with-input-meta heldout.yml --postprocess dump_results --iterations $HO_N --batch-size 1 --output-dir inf > inference.log 2>&1" || true
      # Each iteration's output (iter_<i>_attach_*_<shape>.tensor), and each input's dump checked equal to the
      # .npy that line fed, so a port fed the wrong file (left for right, a misread line) is caught.
      $PY - "$D/inf" "$M/$V/heldout.txt" "$M/sets/heldout" "$LIDS" "$V" "$M/${V}_${T}_sim.npy" <<'P' || return 1
import glob, os, re, sys
import numpy as np
inf, listing, held, lids, kind, out = sys.argv[1:7]
lids = lids.split()
shape = {'eyes': '1_512_1_1', '3in': '1_3_1_1', 'one': '1_3_1_1'}[kind]
lines = [l.split() for l in open(listing) if l.strip()]
rows, checked, missing = [], 0, 0
for i, files in enumerate(lines):
    dumps = [p for p in glob.glob(os.path.join(inf, f'iter_{i}_*.tensor')) if not p.endswith('.qnt.tensor')]
    outs = [p for p in dumps if os.path.basename(p).startswith(f'iter_{i}_attach_') and p.endswith(f'_{shape}.tensor')]
    if len(outs) != 1:
        sys.exit(f'iteration {i}: {len(outs)} outputs of shape {shape}')
    rows.append(np.fromfile(outs[0], dtype=np.float32, sep=' '))
    for lid, f in zip(lids, files):
        hits = [p for p in dumps if f'_{lid}_' in os.path.basename(p) and '_attach_' not in os.path.basename(p)]
        if len(hits) != 1:
            missing += 1
            continue
        fed = np.load(os.path.join(held, f.split('/heldout/', 1)[1])).reshape(-1)
        got = np.fromfile(hits[0], dtype=np.float32, sep=' ').reshape(-1)
        if got.size != fed.size or np.abs(got - fed).max() > 1e-3 * max(1.0, np.abs(fed).max()):
            sys.exit(f'iteration {i}: input {lid} is not {f}')
        checked += 1
np.save(out, np.array(rows))
print(len(rows), 'simulated;', checked, 'input dumps checked equal to the files fed;', missing, 'input dumps not found')
if missing:
    print('WARNING: some input dumps were not found by lid; check the port order by hand (generated_inputmeta.yml)')
P
      rm -rf "$D/inf"
    fi
    $PY "$TOOLS/compare_gaze_adas.py" "$V" "$M/${V}_${T}_sim.npy" "$M/sets/heldout" "$M/out/gaze_adas_tail.npz" | tee "$M/out/${V}_${T}_compare.txt" \
      || { echo "COMPARE FAILED: $V $T"; return 1; }
    if [ ! -f "$D/wksp/${N}_${T}_nbg_unify/network_binary.nb" ]; then
      log "export $V $T for $TARGET"
      $ACU "cd $W/$V/$T && rm -rf wksp && $PEG export ovxlib --model $N.json --model-data $N.data --dtype quantized --model-quantize ${N}_$T.quantize --target-ide-project linux64 --with-input-meta calib.yml --output-path wksp/${N}_$T/${N}_$T --save-fused-graph --pack-nbg-unify --optimize $TARGET --viv-sdk \$VIV_SDK > export.log 2>&1" || true
      test -s "$D/wksp/${N}_${T}_nbg_unify/network_binary.nb" || { echo "EXPORT FAILED: $V $T"; grep -iE 'error|fatal' "$D/export.log" | tail -8; return 1; }
    fi
    name=$N$([ "$V" = eyes ] && echo _60x120 || true)$([ "$V" = one ] && echo _60x121 || true)_$([ "$T" = i16 ] && echo int16 || echo uint8)
    cp "$D/wksp/${N}_${T}_nbg_unify/network_binary.nb" "$M/out/$name.nb" \
      && cp "$D/wksp/${N}_${T}_nbg_unify/nbg_meta.json" "$M/out/$name.nbg_meta.json" \
      && cp "$D/${N}_$T.quantize" "$M/out/$name.quantize" \
      || { echo "COPY FAILED: $V $T (the .nb, its .nbg_meta.json or its .quantize)"; return 1; }
    ls -la "$M/out/$name.nb"
  done
}

# Each variant asked is required. `one` runs in a subshell of its own with errexit on, never in an OR list: there
# errexit would be ignored inside it, so a failed step (a comparison, a copy) would go on to export and look like
# success. The other variants still run; any that failed is named at the end and the script exits non-zero.
FAILED=""
for V in $VARIANTS; do
  set +e
  ( set -e; one "$V" )
  rc=$?
  set -e
  [ "$rc" -eq 0 ] || { echo "$V: not converted (see above)"; FAILED="$FAILED $V"; }
done
( cd "$M/out" && sha256sum *.nb > SHA256SUMS 2>/dev/null || true )
log "done: $M/out"
ls -la "$M/out"
if [ -n "$FAILED" ]; then echo "FAILED:$FAILED"; exit 1; fi
