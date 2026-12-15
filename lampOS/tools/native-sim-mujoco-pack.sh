#!/usr/bin/env bash
# What `native-sim.sh --mujoco` downloads: the MuJoCo world's scripts, the lamp model built from the CAD, and the pinned packages.
#   native-sim-mujoco-pack.sh MODEL_DIR OUT_DIR      (MODEL_DIR: tools/mujoco/lamp/build_assets.py --out MODEL_DIR)
set -euo pipefail
model=$1 out=$2 name=lamp-sim-mujoco
tools=$(cd "$(dirname "$0")" && pwd)
[ -f "$model/lamp.xml" ] || { echo "native-sim-mujoco-pack: no lamp.xml in $model" >&2; exit 2; }
mkdir -p "$out"; out=$(cd "$out" && pwd)
work=$(mktemp -d); trap 'rm -rf "$work"' EXIT
mkdir -p "$work/world" "$work/lamp/build"
cp "$tools/mujoco/world/mujoco_body.py" "$work/world/"
cp "$tools/mujoco/lamp/lamp_model.py" "$tools/mujoco/lamp/live_texture.py" "$work/lamp/"
cp "$tools/mujoco/requirements.lock" "$work/"
cp -R "$model"/. "$work/lamp/build/"
tar -C "$work" -czf "$out/$name.tar.gz" world lamp requirements.lock
(cd "$out" && { sha256sum "$name.tar.gz" 2>/dev/null || shasum -a 256 "$name.tar.gz"; } > "$name.tar.gz.sha256")
echo "$name.tar.gz: $(($(wc -c < "$out/$name.tar.gz") / 1000000)) MB"
