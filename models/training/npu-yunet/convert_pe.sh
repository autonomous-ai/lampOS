#!/bin/bash
# Perception Encoder Core S16's image tower at 256 (pe_core_s16_image_256.onnx: pixel_values [1, 3, 256, 256],
# (v / 255 - 0.5) / 0.5 -> image_embeds [1, 384]) -> an A733 NPU network binary, int16 dynamic fixed point,
# simulated in ACUITY on held-out Charades frames, a few run as the .nb itself on Vivante's NPU simulator, and
# compared with float (cosine, and the activity head's read), as convert_expression.sh does for the expression model.
#
# The .nb takes the frame's middle 256 x 256 as u8 bytes, interleaved (HWC, R, G, B): an IMAGE_RGB pre-process node
# inside does the model's (v - 127.5) / 127.5 and makes the planes.
#
# Runs on the x86-64 host in its own work dir <HN> (made by run_remote_mc.sh), with the toolkit, venv and container
# convert_yunet.sh set up in <SN>.
#
# Usage: convert_pe.sh <HN> <pe_core_s16_image_256.onnx> <sets dir> <head.json>
#   sets dir: make_pe_set.py's out: {calib,heldout}/<name>.npy (u8 [256, 256, 3]) and {calib,heldout}.tsv
# Env: HO_N (held-out frames ACUITY simulates; all by default), SIM_N (frames the .nb runs on Vivante's simulator;
#   32), CHUNK (frames a `pegasus inference` run; 300), SIM_JOBS (4).
#   ALGO (ACUITY's quantize algorithm: normal by default, or kl_divergence), Q (the variant's folder: i16 by
#   default), ONLY_SIM=1 (quantize and simulate in ACUITY only: no export, no .nb simulation, no out/).
# Results: <HN>/work/pe/out/. Delete <HN>/work/pe to redo it.
set -euo pipefail
HN=$(cd "${1:?usage}" && pwd)
SRC=$(realpath "${2:?vision_model.onnx}")
SETS=$(realpath "${3:?sets dir}")
HEAD_JSON=$(realpath "${4:?head json}")
TOOLS=$(cd "$(dirname "$0")" && pwd)
TARGET=VIP9000NANODI_PID0X1000003B
SIDE=256
SIM_N=${SIM_N:-32}
CHUNK=${CHUNK:-300}
SIM_JOBS=${SIM_JOBS:-4}
. "$HN/env.sh"
PY="$SN/venv/bin/python -I"
ACU="$HN/acu.sh"
PEG='python3 $ACUITY_PATH/pegasus.py'
R=$HN/work
M=$R/pe
MEAN=127.5,127.5,127.5
SCALE=0.00784313725490196,0.00784313725490196,0.00784313725490196
log() { printf '\n== %s pe %s\n' "$(date -u +%H:%M:%S)" "$*"; }
mkdir -p "$M/model" "$M/sets" "$M/out" "$M/npz" "$R/tmp"
cp "$TOOLS/nbg_sim.sh" "$R/nbg_sim.sh"

# One variant: quantise, simulate the held-out frames in ACUITY (in chunks,
# each chunk's dumps read and deleted), export with the driver's operation
# table in the log, and run the .nb on Vivante's simulator.
variant() {
  local q=$1 quantizer=$2 qtype=$3
  local label=c_$q D=$M/$q B=$M/base
  local CAL_N HO_N n c
  CAL_N=$(wc -l < "$M/sets/calib.txt"); HO_N=$(wc -l < "$M/sets/ho.txt")
  mkdir -p "$D/chunks"
  cp -n "$B/model.json" "$B/model.data" "$D/" 2>/dev/null || true
  $PY "$TOOLS/make_inputmeta_rgb.py" $SIDE "$LID" /work/pe/sets/calib.txt "$D/calib.yml" --mean $MEAN --scale $SCALE
  if [ ! -f "$D/model_$q.quantize" ]; then
    log "$label quantize ($quantizer $qtype, $CAL_N frames)"
    $ACU "cd pe/$q && $PEG quantize --model model.json --model-data model.data --device CPU --with-input-meta calib.yml --rebuild --model-quantize model_$q.quantize --quantizer $quantizer --qtype $qtype --algorithm ${ALGO:-normal} --batch-size 1 --iterations $CAL_N > quantize.log 2>&1"
    grep -q "Error(0)" "$D/quantize.log"
  fi
  if [ ! -f "$D/chunks/all.done" ]; then
    log "$label simulate in ACUITY ($HO_N frames, $CHUNK a run)"
    ( cd "$D/chunks" && split -d -a 2 -l "$CHUNK" "$M/sets/ho.txt" c_ )
    for c in "$D"/chunks/c_??; do
      n=$(basename "$c")
      [ -f "$c.done" ] && continue
      $PY "$TOOLS/make_inputmeta_rgb.py" $SIDE "$LID" /work/pe/$q/chunks/$n "$c.yml" --mean $MEAN --scale $SCALE
      $ACU "cd pe/$q && rm -rf inf_$n && $PEG inference --model model.json --model-data model.data --model-quantize model_$q.quantize --dtype quantized --device CPU --with-input-meta chunks/$n.yml --postprocess dump_results --iterations $(wc -l < "$c") --batch-size 1 --output-dir inf_$n > chunks/$n.log 2>&1"
      $PY "$TOOLS/acuity_run.py" "$D/inf_$n" "$c" "$R" "$M/npz/acuity_$label" --outputs image_embeds --input-scale $SCALE --input-mean $MEAN
      rm -rf "$D/inf_$n"
      touch "$c.done"
    done
    touch "$D/chunks/all.done"
  fi
  [ -n "${ONLY_SIM:-}" ] && { log "$label simulated in ACUITY only"; return; }
  local W=$D/wksp/${label}_nbg_unify
  if [ ! -f "$W/network_binary.nb" ]; then
    log "$label export for $TARGET"
    $ACU "export VIV_VX_DEBUG_LEVEL=1; cd pe/$q && rm -rf wksp && $PEG export ovxlib --model model.json --model-data model.data --dtype quantized --model-quantize model_$q.quantize --target-ide-project linux64 --with-input-meta calib.yml --output-path wksp/$label/$label --save-fused-graph --pack-nbg-unify --optimize $TARGET --viv-sdk \$VIV_SDK > export.log 2>&1"
    grep -q "Error(0)" "$D/export.log"
    if grep -q -i "fatal\|segmentation" "$D/export.log"; then echo "export $label crashed" >&2; exit 1; fi
    test -s "$W/network_binary.nb"
  fi
  $PY "$TOOLS/npu_targets.py" "$D/export.log" --json "$D/targets.json" > "$D/targets.txt"
  if [ ! -d "$M/npz/nb_$label" ]; then
    log "$label simulate the .nb ($SIM_N frames, $SIM_JOBS at once)"
    rm -rf "$M/simruns/$label"
    $ACU "bash /work/nbg_sim.sh pe/$q/wksp/${label}_nbg_unify /work/pe/sim_inputs /work/pe/simruns/$label $SIM_JOBS > /work/pe/$q/nbsim.log 2>&1"
    $PY "$TOOLS/nbg_io.py" collect "$W/nbg_meta.json" "$M/simruns/$label" "$M/npz/nb_$label" --names image_embeds
    rm -rf "$M/simruns/$label"
  fi
  log "$label done"
}

# 1. The cut: batch 1, 256, the shape arithmetic folded.
if [ ! -f "$M/model/pe256_cut.onnx" ]; then
  log cut
  $PY "$TOOLS/cut_static.py" "$SRC" "$M/model/pe256_cut.onnx" $SIDE
fi
# 2. The frames: ACUITY's float planes and the .nb's raw bytes.
for s in calib heldout; do
  if [ ! -f "$M/sets/$s.txt" ]; then
    $PY "$TOOLS/hands_npu_io.py" prep "$SETS/$s" "$M/sets/$s" "/work/pe/sets/$s"
  fi
done
head -n "${HO_N:-1000000}" "$M/sets/heldout.txt" > "$M/sets/ho.txt"
[ -d "$M/sim_inputs" ] || $PY "$TOOLS/mc_npu_io.py" pick "$M/sets/heldout/dat" "$M/sets/ho.txt" "$SIM_N" "$M/sim_inputs"
# 3. Import.
B=$M/base
if [ ! -f "$B/model.data" ]; then
  log import
  mkdir -p "$B"
  cp "$M/model/pe256_cut.onnx" "$B/model.onnx"
  $ACU "cd pe/base && $PEG import onnx --model model.onnx --output-model model.json --output-data model.data > import.log 2>&1 && $PEG generate inputmeta --model model.json --input-meta-output generated_inputmeta.yml >> import.log 2>&1"
  grep -q "Error(0)" "$B/import.log"
fi
LID=$(sed -n 's/^ *- lid: *//p' "$B/generated_inputmeta.yml" | head -1)
# 4. int16 and uint8 at once.
variant ${Q:-i16} dynamic_fixed_point int16
[ -n "${ONLY_SIM:-}" ] && exit 0

# 5. Compare with float on the held-out frames.
log compare
$PY "$TOOLS/compare_pe.py" --set "$SETS/heldout" --frames "$SETS/heldout.tsv" --head "$HEAD_JSON" \
  --onnx "$M/model/pe256_cut.onnx" \
  --run "int16 ACUITY sim=$M/npz/acuity_c_i16" --run "int16 .nb NPU sim=$M/npz/nb_c_i16" \
  --out "$M/out/check_compare.json" > "$M/out/check_compare.md"
cat "$M/out/check_compare.md"

W=$M/i16/wksp/c_i16_nbg_unify
name=pe_core_s16_image_256_int16
cp "$W/network_binary.nb" "$M/out/$name.nb"
cp "$W/nbg_meta.json" "$M/out/$name.nbg_meta.json"
$PY "$TOOLS/mc_npu_io.py" meta pe "$W/nbg_meta.json" "$M/out/$name.nb" "$M/out/$name.tensors.json" $SIDE
cp "$M/i16/model_i16.quantize" "$M/out/$name.quantize"
cp "$M/i16/targets.json" "$M/out/$name.targets.json"
cp "$M/i16/targets.txt" "$M/out/$name.targets.txt"
cp "$M/model/pe256_cut.onnx" "$M/out/pe_core_s16_image_256_cut.onnx"
( cd "$M/out" && sha256sum *.nb *.onnx > SHA256SUMS )
log "done: $M/out"
ls -la "$M/out"
