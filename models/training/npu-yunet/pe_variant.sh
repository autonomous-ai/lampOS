#!/bin/bash
# One quantisation variant of Perception Encoder Core S16's image tower at 256 (the activity read, #10814), on the
# x86-64 host, in convert_pe.sh's work dir (its cut, import and frames must exist: run convert_pe.sh once first):
# quantise, optionally make it a hybrid (some layers kept at another type), simulate frames in ACUITY, export the .nb
# for the A733 NPU with the driver's operation table and its performance model's estimates, and run a few frames as
# the .nb on Vivante's simulator.
#
# Usage: pe_variant.sh <HN> <Q> <quantizer> <qtype> [more `pegasus quantize` args...]
#   Q: the variant's folder under work/pe/ (e.g. i16_mle); quantizer/qtype as `pegasus quantize` takes them.
# Env:
#   ALGO        quantize algorithm (normal)
#   CALIB       calibration list under work/pe/sets (calib.txt); its frames .npy -> .dat as convert_pe.sh makes them
#   HYBRID      a file of "<layer name> <dtype>" lines (dtype e.g. float32, dynamic_fixed_point-i16): written into
#               the table's customized_quantize_layers, then `pegasus quantize --hybrid`
#   FRAMES      the frame list to simulate in ACUITY (work/pe/sets/ho.txt); OUTTAG names its npz folder (acuity_c_Q)
#   NOSIM=1     skip the ACUITY simulation; NOEXPORT=1 skip the export; NBSIM=1 also run the .nb on the simulator
#   CHUNK       frames a `pegasus inference` run (300)
set -euo pipefail
HN=$(cd "${1:?usage}" && pwd)
Q=${2:?Q}; QUANTIZER=${3:?quantizer}; QTYPE=${4:?qtype}; shift 4
TOOLS=$(cd "$(dirname "$0")" && pwd)
TARGET=VIP9000NANODI_PID0X1000003B
SIDE=256
CHUNK=${CHUNK:-300}
. "$HN/env.sh"
PY="$SN/venv/bin/python -I"
ACU="$HN/acu.sh"
PEG='python3 $ACUITY_PATH/pegasus.py'
R=$HN/work
M=$R/pe
B=$M/base
D=$M/$Q
MEAN=127.5,127.5,127.5
SCALE=0.00784313725490196,0.00784313725490196,0.00784313725490196
CALIB=${CALIB:-calib.txt}
FRAMES=${FRAMES:-$M/sets/ho.txt}
OUTTAG=${OUTTAG:-acuity_c_$Q}
log() { printf '\n== %s pe %s %s\n' "$(date -u +%H:%M:%S)" "$Q" "$*"; }
LID=$(sed -n 's/^ *- lid: *//p' "$B/generated_inputmeta.yml" | head -1)
mkdir -p "$D/chunks_$OUTTAG"
cp -n "$B/model.json" "$B/model.data" "$D/" 2>/dev/null || true
$PY "$TOOLS/make_inputmeta_rgb.py" $SIDE "$LID" "/work/pe/sets/$CALIB" "$D/calib.yml" --mean $MEAN --scale $SCALE
CAL_N=$(wc -l < "$M/sets/$CALIB")

if [ ! -f "$D/quantized.done" ]; then
  log "quantize ($QUANTIZER $QTYPE ${ALGO:-normal} $*, $CAL_N frames)"
  $ACU "cd pe/$Q && $PEG quantize --model model.json --model-data model.data --device CPU --with-input-meta calib.yml --rebuild --model-quantize model_$Q.quantize --quantizer $QUANTIZER --qtype $QTYPE --algorithm ${ALGO:-normal} --batch-size 1 --iterations $CAL_N $* > quantize.log 2>&1"
  grep -q "Error(0)" "$D/quantize.log" || { tail -30 "$D/quantize.log"; exit 1; }
  if [ -n "${HYBRID:-}" ]; then
    log "hybrid: $(wc -l < "$HYBRID") layers"
    cp "$D/model_$Q.quantize" "$D/model_$Q.quantize.before_hybrid"
    $PY - "$D/model_$Q.quantize" "$HYBRID" <<'EOF'
import sys
path, spec = sys.argv[1], sys.argv[2]
layers = [l.split() for l in open(spec) if l.strip() and not l.startswith("#")]
text = open(path).read().splitlines()
out, skip = [], False
for line in text:
    if line.startswith("customized_quantize_layers:"):
        skip = True
        continue
    if skip and (line.startswith("  ") or not line.strip()):
        continue
    skip = False
    out.append(line)
out.append("customized_quantize_layers:")
for name, dtype in layers:
    out.append("  %s: %s" % (name, dtype))
open(path, "w").write("\n".join(out) + "\n")
EOF
    $ACU "cd pe/$Q && $PEG quantize --model model.json --model-data model.data --device CPU --with-input-meta calib.yml --hybrid --model-quantize model_$Q.quantize --quantizer $QUANTIZER --qtype $QTYPE --algorithm ${ALGO:-normal} --batch-size 1 --iterations $CAL_N > hybrid.log 2>&1"
    grep -q "Error(0)" "$D/hybrid.log" || { tail -30 "$D/hybrid.log"; exit 1; }
  fi
  touch "$D/quantized.done"
fi

if [ -z "${NOSIM:-}" ] && [ ! -f "$D/chunks_$OUTTAG/all.done" ]; then
  log "simulate in ACUITY ($(wc -l < "$FRAMES") frames, $CHUNK a run) -> $OUTTAG"
  ( cd "$D/chunks_$OUTTAG" && split -d -a 3 -l "$CHUNK" "$FRAMES" c_ )
  for c in "$D"/chunks_$OUTTAG/c_???; do
    n=$(basename "$c")
    [ -f "$c.done" ] && continue
    $PY "$TOOLS/make_inputmeta_rgb.py" $SIDE "$LID" "/work/pe/$Q/chunks_$OUTTAG/$n" "$c.yml" --mean $MEAN --scale $SCALE
    $ACU "cd pe/$Q && rm -rf inf_${OUTTAG}_$n && $PEG inference --model model.json --model-data model.data --model-quantize model_$Q.quantize --dtype quantized --device CPU --with-input-meta chunks_$OUTTAG/$n.yml --postprocess dump_results --iterations $(wc -l < "$c") --batch-size 1 --output-dir inf_${OUTTAG}_$n > chunks_$OUTTAG/$n.log 2>&1"
    $PY "$TOOLS/acuity_run.py" "$D/inf_${OUTTAG}_$n" "$c" "$R" "$M/npz/$OUTTAG" --outputs image_embeds --input-scale $SCALE --input-mean $MEAN
    rm -rf "$D/inf_${OUTTAG}_$n"
    touch "$c.done"
  done
  touch "$D/chunks_$OUTTAG/all.done"
fi

[ -n "${NOEXPORT:-}" ] && { log done; exit 0; }
label=c_$Q
W=$D/wksp/${label}_nbg_unify
if [ ! -f "$W/network_binary.nb" ]; then
  log "export for $TARGET"
  $ACU "export VIV_VX_DEBUG_LEVEL=1 NN_EXT_SHOW_PERF=1; cd pe/$Q && rm -rf wksp && $PEG export ovxlib --model model.json --model-data model.data --dtype quantized --model-quantize model_$Q.quantize --target-ide-project linux64 --with-input-meta calib.yml --output-path wksp/$label/$label --save-fused-graph --pack-nbg-unify --optimize $TARGET --viv-sdk \$VIV_SDK > export.log 2>&1"
  grep -q "Error(0)" "$D/export.log" || { tail -30 "$D/export.log"; exit 1; }
  if grep -q -i "fatal\|segmentation" "$D/export.log"; then echo "export $label crashed" >&2; exit 1; fi
  test -s "$W/network_binary.nb"
fi
$PY "$TOOLS/npu_targets.py" "$D/export.log" --json "$D/targets.json" > "$D/targets.txt" || true
ls -l "$W/network_binary.nb" | awk '{print "nb bytes", $5}' > "$D/nb_size.txt"
sha256sum "$W/network_binary.nb" >> "$D/nb_size.txt"
if [ -n "${NBSIM:-}" ] && [ ! -d "$M/npz/nb_$label" ]; then
  log "simulate the .nb ($(ls "$M/sim_inputs" | wc -l) frames)"
  rm -rf "$M/simruns/$label"
  $ACU "bash /work/nbg_sim.sh pe/$Q/wksp/${label}_nbg_unify /work/pe/sim_inputs /work/pe/simruns/$label 4 > /work/pe/$Q/nbsim.log 2>&1"
  $PY "$TOOLS/nbg_io.py" collect "$W/nbg_meta.json" "$M/simruns/$label" "$M/npz/nb_$label" --names image_embeds
  rm -rf "$M/simruns/$label"
fi
log done
