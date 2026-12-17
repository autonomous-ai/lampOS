#!/bin/bash
# The dark detector (YuNet 2023mar's cut graph with weights tuned for the
# eyes' lifted dark pictures) -> the A733 NPU's int16 network binary, checked
# against its float graph on lifted dark pictures before any lamp sees it.
# The same toolkit, container and rules as convert_yunet.sh, which must have
# run first in <SN> (it makes the venv and the container); this run keeps its
# own files in <HN>, and the container sees only <HN>/work.
#
# Usage:
#   convert_yunet_dark.sh <HN> <SN> <dark cut.onnx> <DARK FACE jpg dir> <labels dir> <crops dir> <index.jsonl>
#     dark cut.onnx  the tuned graph, cut as cut_yunet.py cuts YuNet (the same
#                    nodes and names: the training writes its weights into it)
#     jpg dir        DARK FACE's training images as <n>.jpg; labels: <n>.txt
#     crops, index   the desk-framed crops (datasets/darkface/prepared)
# Results: <HN>/work/out/. Delete <HN>/work to redo it. Pictures are made on
# the host and deleted at the end; none is kept or leaves it.
set -euo pipefail
HN=$(mkdir -p "${1:?usage}" && cd "$1" && pwd)
SN=$(cd "${2:?toolkit dir}" && pwd)
MODEL=$(realpath "${3:?dark cut onnx}")
JPG=$(realpath "${4:?jpg dir}")
LABELS=$(realpath "${5:?labels dir}")
CROPS=$(realpath "${6:?crops dir}")
INDEX=$(realpath "${7:?index.jsonl}")
TOOLS=$(cd "$(dirname "$0")" && pwd)
TARGET=VIP9000NANODI_PID0X1000003B
SIM_JOBS=${SIM_JOBS:-3}
log() { printf '\n== %s %s\n' "$(date -u +%H:%M:%S)" "$*"; }

mkdir -p "$HN"/{tmp,home,cache,shm,work/tmp,work/sets,work/model,work/out,work/npz}
cat > "$HN/env.sh" <<EOF
# The dark detector's conversion: its files in $HN; the toolkit, venv and container are $SN's.
HN=$HN
SN=$SN
export HN SN
export HOME=\$HN/home TMPDIR=\$HN/tmp TMP=\$HN/tmp TEMP=\$HN/tmp UDOCKER_TMP=\$HN/tmp
export XDG_CACHE_HOME=\$HN/cache
export UDOCKER_DIR=\$SN/udocker
export CUDA_VISIBLE_DEVICES="" NVIDIA_VISIBLE_DEVICES=none
export OMP_NUM_THREADS=4 OPENBLAS_NUM_THREADS=4 MKL_NUM_THREADS=4
EOF
cat > "$HN/acu.sh" <<'EOF'
#!/bin/bash
# The rootless ACUITY container; only /work (= $HN/work) is shared, no GPU.
. "$(cd "$(dirname "$0")" && pwd)/env.sh"
exec nice -n 10 $SN/venv/bin/udocker --allow-root --quiet run --nobanner --nosysdirs \
  -v /proc -v /sys -v /dev/null -v /dev/zero -v /dev/urandom -v /dev/random \
  -v $HN/shm:/dev/shm -v $HN/work:/work \
  --env=CUDA_VISIBLE_DEVICES= --env=HOME=/root --env=TMPDIR=/work/tmp \
  --env=OMP_NUM_THREADS=4 --env=TF_NUM_INTRAOP_THREADS=4 --env=TF_NUM_INTEROP_THREADS=2 \
  --env=ACUITY_PATH=/root/acuity-toolkit-whl-6.30.22/bin \
  --env=VIV_SDK=/root/Vivante_IDE/VivanteIDE5.11.0/cmdtools \
  --env=VSIMULATOR_CONFIG=VIP9000NANODI_PID0X1000003B --env=VSIMULATOR_SHADER_CORE_COUNT=1 \
  --env=PATH=/usr/local/sbin:/usr/local/bin:/usr/sbin:/usr/bin:/sbin:/bin \
  -w /work acuity /bin/bash -c "$*"
EOF
chmod +x "$HN/acu.sh"
. "$HN/env.sh"
PY="$SN/venv/bin/python -I"
ACU="$HN/acu.sh"
PEG='python3 $ACUITY_PATH/pegasus.py'
R=$HN/work

# 1. The graph: the tuned cut, checked to be YuNet's cut with other numbers.
if [ ! -f "$R/model/yunet_dark_320x256_cut.onnx" ]; then
  log "model"
  cp "$MODEL" "$R/model/yunet_dark_320x256_cut.onnx"
  $PY - "$R/model/yunet_dark_320x256_cut.onnx" <<'EOF'
import collections, sys, onnx
m = onnx.load(sys.argv[1])
ops = collections.Counter(n.op_type for n in m.graph.node)
assert ops == {"Conv": 53, "Relu": 15, "Sigmoid": 6, "MaxPool": 4, "Resize": 2, "Add": 2}, ops
assert [o.name for o in m.graph.output] == ["cls_8", "cls_16", "cls_32", "obj_8", "obj_16", "obj_32",
                                             "bbox_8", "bbox_16", "bbox_32", "kps_8", "kps_16", "kps_32"]
print("YuNet's cut graph:", dict(ops))
EOF
fi

# 2. Lifted dark pictures: 300 to calibrate (DARK FACE's training images), 60
#    to check (its held-out desk-framed crops).
if [ ! -f "$R/sets/heldout.txt" ]; then
  log "pictures"
  $PY "$TOOLS/make_dark_set.py" --calibrate --jpg "$JPG" --labels "$LABELS" --count 300 --seed 20261216 --out "$R/sets/calib"
  $PY "$TOOLS/make_dark_set.py" --check --crops "$CROPS" --index "$INDEX" --count 60 --out "$R/sets/heldout"
  for s in calib heldout; do
    ls "$R/sets/$s/tensors" | sed "s#^#/work/sets/$s/tensors/#" > "$R/sets/$s.txt"
  done
fi

# 3. Import.
if [ ! -f "$R/base/yunet.data" ]; then
  log "import"
  mkdir -p "$R/base"
  cp "$R/model/yunet_dark_320x256_cut.onnx" "$R/base/yunet.onnx"
  $ACU "cd base && $PEG import onnx --model yunet.onnx --output-model yunet.json --output-data yunet.data > import.log 2>&1 && $PEG generate inputmeta --model yunet.json --input-meta-output generated_inputmeta.yml >> import.log 2>&1"
  grep -q "Error(0)" "$R/base/import.log"
fi
LID=$(sed -n 's/^ *- lid: *//p' "$R/base/generated_inputmeta.yml" | head -1)

# 4. int16 dynamic fixed point with the u8 planar pass-through node, as
#    YuNet's: quantise on 300, simulate the 60 in ACUITY, export with the
#    driver's performance model printed (NN_EXT_SHOW_PERF).
D=$R/i16
mkdir -p "$D"
cp -n "$R/base/yunet.json" "$R/base/yunet.data" "$D/"
$PY "$TOOLS/make_inputmeta.py" planar-u8 "$LID" /work/sets/calib.txt "$D/calib.yml"
$PY "$TOOLS/make_inputmeta.py" planar-u8 "$LID" /work/sets/heldout.txt "$D/heldout.yml"
if [ ! -f "$D/yunet_i16.quantize" ]; then
  log "quantize int16 (300 pictures)"
  $ACU "cd i16 && $PEG quantize --model yunet.json --model-data yunet.data --device CPU --with-input-meta calib.yml --rebuild --model-quantize yunet_i16.quantize --quantizer dynamic_fixed_point --qtype int16 --algorithm normal --batch-size 1 --iterations 300 > quantize.log 2>&1"
  grep -q "Error(0)" "$D/quantize.log"
fi
if [ ! -d "$R/npz/acuity_i16" ]; then
  log "simulate int16 in ACUITY (60 pictures)"
  $ACU "cd i16 && rm -rf inf && $PEG inference --model yunet.json --model-data yunet.data --model-quantize yunet_i16.quantize --dtype quantized --device CPU --with-input-meta heldout.yml --postprocess dump_results --iterations 60 --batch-size 1 --output-dir inf > inference.log 2>&1"
  $PY "$TOOLS/acuity_run.py" "$D/inf" "$R/sets/heldout.txt" "$R" "$R/npz/acuity_i16"
  rm -rf "$D/inf"
fi
if [ ! -f "$D/wksp/yunet_i16_nbg_unify/network_binary.nb" ]; then
  log "export int16 for $TARGET"
  $ACU "cd i16 && rm -rf wksp && NN_EXT_SHOW_PERF=1 $PEG export ovxlib --model yunet.json --model-data yunet.data --dtype quantized --model-quantize yunet_i16.quantize --target-ide-project linux64 --with-input-meta calib.yml --output-path wksp/yunet_i16/yunet_i16 --save-fused-graph --pack-nbg-unify --optimize $TARGET --viv-sdk \$VIV_SDK > export.log 2>&1"
  grep -q "Error(0)" "$D/export.log"
  if grep -q -i "fatal\|segmentation" "$D/export.log"; then echo "export crashed" >&2; exit 1; fi
  test -s "$D/wksp/yunet_i16_nbg_unify/network_binary.nb"
fi

# 5. The .nb itself on Vivante's NPU simulator, then the comparison with the
#    float graph after the eyes' decode.
if [ ! -d "$R/sim_inputs" ]; then
  $PY "$TOOLS/nbg_io.py" prep "$R/sets/heldout.txt" "$R" "$R/sim_inputs"
fi
cp "$TOOLS/nbg_sim.sh" "$R/nbg_sim.sh"
if [ ! -d "$R/npz/nb_i16" ]; then
  log "simulate the .nb on the NPU simulator (60 pictures, ~9 s each, $SIM_JOBS at once)"
  rm -rf "$R/simruns"
  $ACU "bash /work/nbg_sim.sh i16/wksp/yunet_i16_nbg_unify /work/sim_inputs /work/simruns $SIM_JOBS > /work/i16/nbsim.log 2>&1"
  $PY "$TOOLS/nbg_io.py" collect "$D/wksp/yunet_i16_nbg_unify/nbg_meta.json" "$R/simruns" "$R/npz/nb_i16"
  rm -rf "$R/simruns"
fi
log "compare"
$PY "$TOOLS/compare.py" --set "$R/sets/heldout" --onnx "$R/model/yunet_dark_320x256_cut.onnx" \
  --run "int16 ACUITY sim=$R/npz/acuity_i16" --run "int16 .nb NPU sim=$R/npz/nb_i16" \
  --out "$R/out/check_report.json" | tee "$R/out/check_report.md"

# 6. The driver's estimate of a run: with NN_EXT_SHOW_PERF it prints a block
#    for each operation as it builds the graph, each with its CycleCount (its
#    architecture model's estimate); their sum at the NPU's 1008 MHz.
$PY - "$D/export.log" > "$R/out/perf.txt" <<'EOF'
import re, sys
cycles = [int(m.group(1)) for m in (re.match(r"CycleCount:\s*(\d+)", line.strip())
                                    for line in open(sys.argv[1], errors="replace")) if m]
print(f"{len(cycles)} operation blocks, {sum(cycles)} cycles estimated: {sum(cycles) / 1008e3:.2f} ms at 1008 MHz")
EOF
cat "$R/out/perf.txt"

# 7. Deliverables.
W=$D/wksp/yunet_i16_nbg_unify
name=yunet_dark_320x256_int16
cp "$W/network_binary.nb" "$R/out/$name.nb"
cp "$W/nbg_meta.json" "$R/out/$name.nbg_meta.json"
$PY "$TOOLS/nbg_io.py" meta "$W/nbg_meta.json" "$R/out/$name.nb" "$R/out/$name.tensors.json"
cp "$D/yunet_i16.quantize" "$R/out/$name.quantize"
cp "$R/model/yunet_dark_320x256_cut.onnx" "$R/out/yunet_dark_320x256_cut.onnx"
( cd "$R/out" && sha256sum *.nb *.onnx > SHA256SUMS && stat -c '%s %n' *.nb *.onnx > SIZES )
rm -rf "$R/sets" "$R/sim_inputs"
log "done: $R/out"
ls -la "$R/out"
