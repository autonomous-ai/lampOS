#!/bin/bash
# YuNet 2023mar -> A733 NPU network binaries (.nb), int16 and 8-bit, with a
# check of each against the float ONNX before any lamp sees it.
#
# Runs on an x86-64 Linux host as an ordinary user: no root, no Docker daemon,
# nothing outside <SN>, CPU only (no GPU device is visible in the container).
# ACUITY 6.30.22 (Allwinner's ubuntu-npu:v2.0.10.2 image) runs rootless in
# udocker (PRoot mode). README.md beside this script has the full record.
#
# Usage:
#   convert_yunet.sh <SN> <face_detection_yunet_2023mar.onnx> <faces dir> <backgrounds dir>
#     SN           work directory, created if missing (e.g. ~/scholes-npu)
#     faces        generated faces s0001.jpg ... (strangers-big, any size; 512 px is plenty)
#     backgrounds  look-set COCO pictures obj-01..45.jpg, nolook-01..13.jpg (no people)
# Each stage is skipped when its result is already there; delete
# <SN>/work/run to redo the conversion from the cut onward.
#
# Results: <SN>/work/run/out/ (the .nb files, tensor descriptions, cut ONNX,
# the check report). Licence: the toolkit is Vivante's EULA, use only; never
# copy the toolkit, its image or its archive anywhere else.
set -euo pipefail

SN=$(mkdir -p "${1:?usage: convert_yunet.sh <SN> <yunet.onnx> <faces> <backgrounds>}" && cd "$1" && pwd)
MODEL=$(realpath "${2:?yunet.onnx}")
FACES=$(realpath "${3:?faces dir}")
BGS=$(realpath "${4:?backgrounds dir}")
TOOLS=$(cd "$(dirname "$0")" && pwd)
TARGET=VIP9000NANODI_PID0X1000003B   # the A733's NPU, as lampOS crates/npu names it
SIM_JOBS=${SIM_JOBS:-3}
log() { printf '\n== %s %s\n' "$(date -u +%H:%M:%S)" "$*"; }

# --- 1. A contained environment -------------------------------------------
mkdir -p "$SN"/{dl,tmp,home,cache,config,data,udocker,shm,logs,tools,work/run/tmp}
cat > "$SN/env.sh" <<EOF
# Keep every tool inside $SN on this shared machine.
SN=$SN
export SN
export HOME=\$SN/home
export TMPDIR=\$SN/tmp TMP=\$SN/tmp TEMP=\$SN/tmp UDOCKER_TMP=\$SN/tmp
export XDG_CACHE_HOME=\$SN/cache XDG_CONFIG_HOME=\$SN/config XDG_DATA_HOME=\$SN/data
export PIP_CACHE_DIR=\$SN/cache/pip
export UDOCKER_DIR=\$SN/udocker
# CPU only: hide the GPUs from everything started here.
export CUDA_VISIBLE_DEVICES="" NVIDIA_VISIBLE_DEVICES=none
export OMP_NUM_THREADS=4 OPENBLAS_NUM_THREADS=4 MKL_NUM_THREADS=4
EOF
cat > "$SN/acu.sh" <<EOF
#!/bin/bash
# Run a command in the rootless ACUITY container. Only /work (= $SN/work/run)
# is shared; /dev holds null, zero and random only, so no GPU is reachable.
. $SN/env.sh
exec nice -n 10 \$SN/venv/bin/udocker --allow-root --quiet run --nobanner --nosysdirs \\
  -v /proc -v /sys -v /dev/null -v /dev/zero -v /dev/urandom -v /dev/random \\
  -v \$SN/shm:/dev/shm -v \$SN/work/run:/work \\
  --env=CUDA_VISIBLE_DEVICES= --env=HOME=/root --env=TMPDIR=/work/tmp \\
  --env=OMP_NUM_THREADS=4 --env=TF_NUM_INTRAOP_THREADS=4 --env=TF_NUM_INTEROP_THREADS=2 \\
  --env=ACUITY_PATH=/root/acuity-toolkit-whl-6.30.22/bin \\
  --env=VIV_SDK=/root/Vivante_IDE/VivanteIDE5.11.0/cmdtools \\
  --env=VSIMULATOR_CONFIG=$TARGET --env=VSIMULATOR_SHADER_CORE_COUNT=1 \\
  --env=PATH=/usr/local/sbin:/usr/local/bin:/usr/sbin:/usr/bin:/sbin:/bin \\
  -w /work acuity /bin/bash -c "\$*"
EOF
chmod +x "$SN/acu.sh"
. "$SN/env.sh"
[ "$TOOLS" = "$SN/tools" ] || cp "$TOOLS"/*.py "$TOOLS"/*.sh "$SN/tools/"
PY="$SN/venv/bin/python -I"
ACU="$SN/acu.sh"
PEG='python3 $ACUITY_PATH/pegasus.py'

# --- 2. Python tools and udocker, in a venv under SN --------------------------
if [ ! -x "$SN/venv/bin/udocker" ]; then
  log "venv"
  python3 -m venv --without-pip "$SN/venv"
  curl -fsS -o "$SN/tmp/get-pip.py" https://bootstrap.pypa.io/get-pip.py
  "$SN/venv/bin/python" "$SN/tmp/get-pip.py" -q
  "$SN/venv/bin/pip" install -q --no-cache-dir udocker==1.3.17 numpy==2.5.5 \
    opencv-python-headless==5.1.0.95 onnx==1.23.2 onnxruntime==1.32.0
  "$SN/venv/bin/udocker" --allow-root install
fi

# --- 3. The toolkit: fetch, check, load rootless -------------------------------
if ! "$SN/venv/bin/udocker" --allow-root ps 2>/dev/null | grep -q "'acuity'"; then
  log "toolkit"
  "$TOOLS/fetch_toolkit.sh" "$SN/dl"
  "$TOOLS/setup_toolkit.sh" "$SN"
fi

R=$SN/work/run
mkdir -p "$R/model" "$R/sets" "$R/yunet" "$R/out"

# --- 4. The cut graph --------------------------------------------------------
if [ ! -f "$R/model/yunet_320x256_cut.onnx" ]; then
  log "cut"
  cp "$MODEL" "$R/model/face_detection_yunet_2023mar.onnx"
  $PY "$TOOLS/cut_yunet.py" "$R/model/face_detection_yunet_2023mar.onnx" "$R/model/yunet_320x256_cut.onnx"
fi

# --- 5. Non-personal pictures: 300 to calibrate, 60 held out ----------------
list() { local IFS=,; echo "$*"; }
if [ ! -f "$R/sets/heldout.txt" ]; then
  log "pictures"
  CAL_BG=$(list $(printf "obj-%02d " $(seq 1 36)) $(printf "nolook-%02d " $(seq 1 10)))
  HO_BG=$(list $(printf "obj-%02d " $(seq 37 45)) $(printf "nolook-%02d " $(seq 11 13)))
  $PY "$TOOLS/make_set.py" --model "$R/model/face_detection_yunet_2023mar.onnx" --faces "$FACES" \
    --face-ids 1-330 --backgrounds "$BGS" --bg-names "$CAL_BG" --count 300 --seed 20261204 --out "$R/sets/calib"
  $PY "$TOOLS/make_set.py" --model "$R/model/face_detection_yunet_2023mar.onnx" --faces "$FACES" \
    --face-ids 341-410 --backgrounds "$BGS" --bg-names "$HO_BG" --count 60 --seed 4120612 --out "$R/sets/heldout"
  for s in calib heldout; do
    ls "$R/sets/$s/tensors" | sed "s#^#/work/sets/$s/tensors/#" > "$R/sets/$s.txt"
  done
fi

# --- 6. Import into ACUITY -----------------------------------------------------
if [ ! -f "$R/yunet/base/yunet.data" ]; then
  log "import"
  mkdir -p "$R/yunet/base"
  cp "$R/model/yunet_320x256_cut.onnx" "$R/yunet/base/yunet.onnx"
  $ACU "cd yunet/base && $PEG import onnx --model yunet.onnx --output-model yunet.json --output-data yunet.data > import.log 2>&1 && $PEG generate inputmeta --model yunet.json --input-meta-output generated_inputmeta.yml >> import.log 2>&1"
  grep -q "Error(0)" "$R/yunet/base/import.log"
fi
LID=$(sed -n 's/^ *- lid: *//p' "$R/yunet/base/generated_inputmeta.yml" | head -1)

# --- 7. Quantise, simulate in ACUITY, export --------------------------------
# label quantizer qtype input-mode export?
VARIANTS="i16:dynamic_fixed_point:int16:planar-u8:yes u8:asymmetric_affine:uint8:plain:yes i8:dynamic_fixed_point:int8:planar-u8:no"
for v in $VARIANTS; do
  IFS=: read -r label quantizer qtype mode export <<< "$v"
  D=$R/yunet/$label
  mkdir -p "$D"
  cp -n "$R/yunet/base/yunet.json" "$R/yunet/base/yunet.data" "$D/"
  $PY "$TOOLS/make_inputmeta.py" "$mode" "$LID" /work/sets/calib.txt "$D/calib.yml"
  $PY "$TOOLS/make_inputmeta.py" "$mode" "$LID" /work/sets/heldout.txt "$D/heldout.yml"
  if [ ! -f "$D/yunet_$label.quantize" ]; then
    log "quantize $label ($quantizer $qtype, 300 pictures)"
    $ACU "cd yunet/$label && $PEG quantize --model yunet.json --model-data yunet.data --device CPU --with-input-meta calib.yml --rebuild --model-quantize yunet_$label.quantize --quantizer $quantizer --qtype $qtype --algorithm normal --batch-size 1 --iterations 300 > quantize.log 2>&1"
    grep -q "Error(0)" "$D/quantize.log"
  fi
  if [ ! -d "$R/npz/acuity_$label" ]; then
    log "simulate $label in ACUITY (60 held-out pictures)"
    $ACU "cd yunet/$label && rm -rf inf && $PEG inference --model yunet.json --model-data yunet.data --model-quantize yunet_$label.quantize --dtype quantized --device CPU --with-input-meta heldout.yml --postprocess dump_results --iterations 60 --batch-size 1 --output-dir inf > inference.log 2>&1"
    $PY "$TOOLS/acuity_run.py" "$D/inf" "$R/sets/heldout.txt" "$R" "$R/npz/acuity_$label"
    rm -rf "$D/inf"
  fi
  if [ "$export" = yes ] && [ ! -f "$D/wksp/yunet_${label}_nbg_unify/network_binary.nb" ]; then
    log "export $label for $TARGET"
    $ACU "cd yunet/$label && rm -rf wksp && $PEG export ovxlib --model yunet.json --model-data yunet.data --dtype quantized --model-quantize yunet_$label.quantize --target-ide-project linux64 --with-input-meta calib.yml --output-path wksp/yunet_$label/yunet_$label --save-fused-graph --pack-nbg-unify --optimize $TARGET --viv-sdk \$VIV_SDK > export.log 2>&1"
    grep -q "Error(0)" "$D/export.log"
    if grep -q -i "fatal\|segmentation" "$D/export.log"; then echo "export $label crashed" >&2; exit 1; fi
    test -s "$D/wksp/yunet_${label}_nbg_unify/network_binary.nb"
  fi
done

# --- 8. Run the exported .nb itself on Vivante's NPU simulator --------------
if [ ! -d "$R/sim_inputs" ]; then
  $PY "$TOOLS/nbg_io.py" prep "$R/sets/heldout.txt" "$R" "$R/sim_inputs"
fi
cp "$TOOLS/nbg_sim.sh" "$R/nbg_sim.sh"
for label in i16 u8; do
  if [ ! -d "$R/npz/nb_$label" ]; then
    log "simulate yunet_$label.nb on the NPU simulator (60 pictures, ~9 s each, $SIM_JOBS at once)"
    rm -rf "$R/simruns/$label"
    $ACU "bash /work/nbg_sim.sh yunet/$label/wksp/yunet_${label}_nbg_unify /work/sim_inputs /work/simruns/$label $SIM_JOBS > /work/yunet/$label/nbsim.log 2>&1"
    $PY "$TOOLS/nbg_io.py" collect "$R/yunet/$label/wksp/yunet_${label}_nbg_unify/nbg_meta.json" "$R/simruns/$label" "$R/npz/nb_$label"
    rm -rf "$R/simruns/$label"
  fi
done

# --- 9. Compare with the float ONNX after the lamp's decode ------------------
log "compare"
$PY "$TOOLS/compare.py" --set "$R/sets/heldout" --onnx "$R/model/yunet_320x256_cut.onnx" \
  --run "int16 ACUITY sim=$R/npz/acuity_i16" --run "int16 .nb NPU sim=$R/npz/nb_i16" \
  --run "uint8 ACUITY sim=$R/npz/acuity_u8" --run "uint8 .nb NPU sim=$R/npz/nb_u8" \
  --run "int8-DFP ACUITY sim=$R/npz/acuity_i8" \
  --out "$R/out/check_report.json" | tee "$R/out/check_report.md"

# --- 10. Deliverables -------------------------------------------------------
for label in i16 u8; do
  W=$R/yunet/$label/wksp/yunet_${label}_nbg_unify
  name=yunet_2023mar_320x256_$([ $label = i16 ] && echo int16 || echo uint8)
  cp "$W/network_binary.nb" "$R/out/$name.nb"
  cp "$W/nbg_meta.json" "$R/out/$name.nbg_meta.json"
  $PY "$TOOLS/nbg_io.py" meta "$W/nbg_meta.json" "$R/out/$name.nb" "$R/out/$name.tensors.json"
  cp "$R/yunet/$label/yunet_$label.quantize" "$R/out/$name.quantize"
done
cp "$R/model/yunet_320x256_cut.onnx" "$R/out/yunet_2023mar_320x256_cut.onnx"
{
  echo "acuity $($ACU "pip3 show acuity 2>/dev/null | sed -n 's/^Version: //p'")"
  echo "vivante_ide $($ACU 'head -1 $VIV_SDK/VERSION')"
  echo "target $TARGET"
  $PY -c "import numpy, onnx, onnxruntime, cv2; print('host numpy', numpy.__version__, 'onnx', onnx.__version__, 'onnxruntime', onnxruntime.__version__, 'opencv', cv2.__version__)"
} > "$R/out/versions.txt"
( cd "$R/out" && sha256sum *.nb *.onnx > SHA256SUMS )
log "done: $R/out"
ls -la "$R/out"
