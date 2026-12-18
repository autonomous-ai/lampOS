#!/bin/bash
# HSEmotion's expression model (enet_b0_8_best_vgaf.onnx: EfficientNet-B0,
# 8 AffectNet classes) -> A733 NPU network binaries at 224 and 112 px, int16
# dynamic fixed point and uint8 asymmetric affine per tensor, each simulated
# in ACUITY on the held-out RAF-DB faces, a few run as the .nb itself on
# Vivante's NPU simulator, and compared with float, as convert_mesh.sh and
# convert_hands.sh do for theirs.
#
# Each .nb takes the face's u8 bytes, interleaved (HWC, R, G, B): an IMAGE_RGB
# pre-process node inside does the model's ImageNet normalisation,
# (v / 255 - mean) / std, and makes the planes.
#
# Runs on the x86-64 host in its own work dir <HN> (made by run_remote_mc.sh:
# env.sh, acu.sh, <HN>/work mounted as /work), with the toolkit, venv and
# container convert_yunet.sh set up in <SN>.
#
# Usage: convert_expression.sh <HN> <enet_b0_8_best_vgaf.onnx> <sets dir>
#   sets dir: make_expression_set.py's out: <side>/{calib,heldout}/<name>.npy
#             (u8 [side, side, 3]) and heldout.tsv (labels)
# Env: SIDES ("224 112"), QS ("i16 u8": the quantisations made; the desk-size
#   model, 18 Dec, is made "i16" alone), NAME (hsemotion_enet_b0: the
#   deliverables' stem; the desk-size model's is hsemotion_enet_b0_desk),
#   HO_N (held-out faces ACUITY simulates; all by default), SIM_N (faces the
#   .nb runs on Vivante's simulator; 40), CHUNK (faces a `pegasus inference`
#   run; its text dumps are about 3 MB a face at 224), SIM_JOBS (4).
# Results: <HN>/work/expression/out/. Delete <HN>/work/expression to redo it.
set -euo pipefail
HN=$(cd "${1:?usage}" && pwd)
SRC=$(realpath "${2:?enet_b0_8_best_vgaf.onnx}")
SETS=$(realpath "${3:?sets dir}")
TOOLS=$(cd "$(dirname "$0")" && pwd)
TARGET=VIP9000NANODI_PID0X1000003B
SIDES=${SIDES:-"224 112"}
QS=${QS:-"i16 u8"}
NAME=${NAME:-hsemotion_enet_b0}
SIM_N=${SIM_N:-40}
CHUNK=${CHUNK:-400}
SIM_JOBS=${SIM_JOBS:-4}
. "$HN/env.sh"
PY="$SN/venv/bin/python -I"
ACU="$HN/acu.sh"
PEG='python3 $ACUITY_PATH/pegasus.py'
R=$HN/work
M=$R/expression
# ImageNet's mean and 1 / std, on bytes: 255 * mean, 1 / (255 * std).
MEAN=123.675,116.28,103.53
SCALE=0.017124753831663668,0.01750700280112045,0.017429193899782137
log() { printf '\n== %s expression %s\n' "$(date -u +%H:%M:%S)" "$*"; }
mkdir -p "$M/model" "$M/sets" "$M/out" "$M/npz" "$R/tmp"
cp "$TOOLS/nbg_sim.sh" "$R/nbg_sim.sh"

# One variant at one side: quantise, simulate the held-out faces in ACUITY
# (in chunks, each chunk's dumps read and deleted), export with the driver's
# operation table in the log, and run the .nb on Vivante's simulator.
variant() {
  local side=$1 q=$2 quantizer=$3 qtype=$4
  local label=e${side}_$q D=$M/e$side/$q B=$M/e$side/base
  local CAL_N HO_N n c
  CAL_N=$(wc -l < "$M/sets/$side/calib.txt"); HO_N=$(wc -l < "$M/sets/$side/ho.txt")
  mkdir -p "$D/chunks"
  cp -n "$B/model.json" "$B/model.data" "$D/" 2>/dev/null || true
  $PY "$TOOLS/make_inputmeta_rgb.py" $side "$LID" /work/expression/sets/$side/calib.txt "$D/calib.yml" --mean $MEAN --scale $SCALE
  if [ ! -f "$D/model_$q.quantize" ]; then
    log "$label quantize ($quantizer $qtype, $CAL_N faces)"
    $ACU "cd expression/e$side/$q && $PEG quantize --model model.json --model-data model.data --device CPU --with-input-meta calib.yml --rebuild --model-quantize model_$q.quantize --quantizer $quantizer --qtype $qtype --algorithm normal --batch-size 1 --iterations $CAL_N > quantize.log 2>&1"
    grep -q "Error(0)" "$D/quantize.log"
  fi
  if [ ! -f "$D/chunks/all.done" ]; then
    log "$label simulate in ACUITY ($HO_N faces, $CHUNK a run)"
    ( cd "$D/chunks" && split -d -a 2 -l "$CHUNK" "$M/sets/$side/ho.txt" c_ )
    for c in "$D"/chunks/c_??; do
      n=$(basename "$c")
      [ -f "$c.done" ] && continue
      $PY "$TOOLS/make_inputmeta_rgb.py" $side "$LID" /work/expression/e$side/$q/chunks/$n "$c.yml" --mean $MEAN --scale $SCALE
      $ACU "cd expression/e$side/$q && rm -rf inf_$n && $PEG inference --model model.json --model-data model.data --model-quantize model_$q.quantize --dtype quantized --device CPU --with-input-meta chunks/$n.yml --postprocess dump_results --iterations $(wc -l < "$c") --batch-size 1 --output-dir inf_$n > chunks/$n.log 2>&1"
      $PY "$TOOLS/acuity_run.py" "$D/inf_$n" "$c" "$R" "$M/npz/acuity_$label" --outputs output --input-scale $SCALE --input-mean $MEAN
      rm -rf "$D/inf_$n"
      touch "$c.done"
    done
    touch "$D/chunks/all.done"
  fi
  local W=$D/wksp/${label}_nbg_unify
  if [ ! -f "$W/network_binary.nb" ]; then
    log "$label export for $TARGET"
    $ACU "export VIV_VX_DEBUG_LEVEL=1; cd expression/e$side/$q && rm -rf wksp && $PEG export ovxlib --model model.json --model-data model.data --dtype quantized --model-quantize model_$q.quantize --target-ide-project linux64 --with-input-meta calib.yml --output-path wksp/$label/$label --save-fused-graph --pack-nbg-unify --optimize $TARGET --viv-sdk \$VIV_SDK > export.log 2>&1"
    grep -q "Error(0)" "$D/export.log"
    if grep -q -i "fatal\|segmentation" "$D/export.log"; then echo "export $label crashed" >&2; exit 1; fi
    test -s "$W/network_binary.nb"
  fi
  $PY "$TOOLS/npu_targets.py" "$D/export.log" --json "$D/targets.json" > "$D/targets.txt"
  if [ ! -d "$M/npz/nb_$label" ]; then
    log "$label simulate the .nb ($SIM_N faces, $SIM_JOBS at once)"
    rm -rf "$M/simruns/$label"
    $ACU "bash /work/nbg_sim.sh expression/e$side/$q/wksp/${label}_nbg_unify /work/expression/sim_inputs/$side /work/expression/simruns/$label $SIM_JOBS > /work/expression/e$side/$q/nbsim.log 2>&1"
    $PY "$TOOLS/nbg_io.py" collect "$W/nbg_meta.json" "$M/simruns/$label" "$M/npz/nb_$label" --names output
    rm -rf "$M/simruns/$label"
  fi
  log "$label done"
}

for side in $SIDES; do
  # 1. The cut: batch 1, this side, the shape arithmetic folded.
  if [ ! -f "$M/model/expr${side}_cut.onnx" ]; then
    log "cut $side"
    $PY "$TOOLS/cut_static.py" "$SRC" "$M/model/expr${side}_cut.onnx" $side
  fi
  # 2. The faces: ACUITY's float planes and the .nb's raw bytes.
  for s in calib heldout; do
    if [ ! -f "$M/sets/$side/$s.txt" ]; then
      mkdir -p "$M/sets/$side"
      $PY "$TOOLS/hands_npu_io.py" prep "$SETS/$side/$s" "$M/sets/$side/$s" "/work/expression/sets/$side/$s"
    fi
  done
  head -n "${HO_N:-1000000}" "$M/sets/$side/heldout.txt" > "$M/sets/$side/ho.txt"
  [ -d "$M/sim_inputs/$side" ] || $PY "$TOOLS/mc_npu_io.py" pick "$M/sets/$side/heldout/dat" "$M/sets/$side/ho.txt" "$SIM_N" "$M/sim_inputs/$side"
  # 3. Import.
  B=$M/e$side/base
  if [ ! -f "$B/model.data" ]; then
    log "import $side"
    mkdir -p "$B"
    cp "$M/model/expr${side}_cut.onnx" "$B/model.onnx"
    $ACU "cd expression/e$side/base && $PEG import onnx --model model.onnx --output-model model.json --output-data model.data > import.log 2>&1 && $PEG generate inputmeta --model model.json --input-meta-output generated_inputmeta.yml >> import.log 2>&1"
    grep -q "Error(0)" "$B/import.log"
  fi
  LID=$(sed -n 's/^ *- lid: *//p' "$B/generated_inputmeta.yml" | head -1)
  # 4. int16 and uint8 at once (those in QS).
  pids=""
  for q in $QS; do
    case $q in
      i16) variant $side i16 dynamic_fixed_point int16 & pids="$pids $!" ;;
      u8) variant $side u8 asymmetric_affine uint8 & pids="$pids $!" ;;
    esac
  done
  for p in $pids; do wait $p; done
done

# 5. Compare with float on each side's held-out faces.
log compare
for side in $SIDES; do
  runs=()
  for q in $QS; do
    t=$([ $q = i16 ] && echo int16 || echo uint8)
    runs+=(--run "$t ACUITY sim=$M/npz/acuity_e${side}_$q" --run "$t .nb NPU sim=$M/npz/nb_e${side}_$q")
  done
  $PY "$TOOLS/compare_expression.py" --set "$SETS/$side/heldout" --labels "$SETS/heldout.tsv" \
    --onnx "$M/model/expr${side}_cut.onnx" --side $side "${runs[@]}" \
    --out "$M/out/check_compare_${side}.json" > "$M/out/check_compare_${side}.md"
  cat "$M/out/check_compare_${side}.md"
done

# 6. Deliverables.
for side in $SIDES; do
  for q in $QS; do
    W=$M/e$side/$q/wksp/e${side}_${q}_nbg_unify
    name=${NAME}_${side}_$([ $q = i16 ] && echo int16 || echo uint8)
    cp "$W/network_binary.nb" "$M/out/$name.nb"
    cp "$W/nbg_meta.json" "$M/out/$name.nbg_meta.json"
    $PY "$TOOLS/mc_npu_io.py" meta expression "$W/nbg_meta.json" "$M/out/$name.nb" "$M/out/$name.tensors.json" $side
    cp "$M/e$side/$q/model_$q.quantize" "$M/out/$name.quantize"
    cp "$M/e$side/$q/targets.json" "$M/out/$name.targets.json"
    cp "$M/e$side/$q/targets.txt" "$M/out/$name.targets.txt"
  done
  cp "$M/model/expr${side}_cut.onnx" "$M/out/${NAME}_${side}_cut.onnx"
done
( cd "$M/out" && sha256sum *.nb *.onnx > SHA256SUMS )
log "done: $M/out"
ls -la "$M/out"
