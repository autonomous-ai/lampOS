#!/bin/sh
# Build and smoke-test on a Linux ARM64 host. No network or compiler on the lamp.
set -eu
src=$(cd "$(dirname "$0")" && pwd)
dest=$(pwd)
tmp=$(mktemp -d)
trap 'rm -rf "$tmp"' EXIT
cd "$tmp"
mkdir -p turn-bench/licenses
ort=onnxruntime-linux-aarch64-1.32.0
fetch() { curl --retry 3 -fsSL "$1" -o "$2"; }
p99=https://huggingface.co/p99lab/turn-1-mini/resolve/d548240397d5449901559eb09f87cdfcad70420e
scicom=https://huggingface.co/Scicom-intl/semantic-vad-eot-whisper-tiny/resolve/86dddafbb85ee3ca19c6efc74ed6f69b27fd1d9c
whisper=https://raw.githubusercontent.com/openai/whisper/v20250625
fetch "https://github.com/microsoft/onnxruntime/releases/download/v1.32.0/$ort.tgz" ort.tgz
fetch https://codeload.github.com/mborgerding/kissfft/tar.gz/refs/tags/131.1.0 kissfft.tgz
fetch "$p99/onnx/turn-1-mini.step.onnx" turn-bench/p99.onnx
fetch "$scicom/onnx/model.int8.onnx" turn-bench/scicom.onnx
fetch "$whisper/whisper/assets/mel_filters.npz" mel.npz
sha256sum -c "$src/sources.sha256"
tar -xzf ort.tgz
tar -xzf kissfft.tgz
fetch "$p99/LICENSE" turn-bench/licenses/p99-LICENSE
fetch "$p99/NOTICE" turn-bench/licenses/p99-NOTICE
cp turn-bench/licenses/p99-LICENSE turn-bench/licenses/Scicom-Apache-2.0
fetch "$whisper/LICENSE" turn-bench/licenses/whisper-LICENSE
cp "$ort/LICENSE" turn-bench/licenses/onnxruntime-LICENSE
cp "$ort/ThirdPartyNotices.txt" turn-bench/licenses/onnxruntime-notices
cp kissfft-131.1.0/COPYING kissfft-131.1.0/LICENSES/* turn-bench/licenses/
unzip -p mel.npz mel_80.npy >turn-bench/mel_80.npy
cc -O3 -c kissfft-131.1.0/kiss_fft.c kissfft-131.1.0/kiss_fftr.c
c++ -O3 -std=c++17 -I "$ort/include" -I kissfft-131.1.0 "$src/bench.cc" kiss_fft.o kiss_fftr.o \
    -L "$ort/lib" -Wl,-rpath,'$ORIGIN' -lonnxruntime -o turn-bench/bench
cp "$ort/lib/libonnxruntime.so.1.32.0" turn-bench/libonnxruntime.so.1
cp "$src/run" "$src/README.md" turn-bench/
(
    cd turn-bench
    sha256sum bench libonnxruntime.so.1 *.onnx mel_80.npy >files.sha256
    core=$(awk '/Cpus_allowed_list/ {gsub(/[-,].*/, "", $2); print $2}' /proc/self/status)
    timeout 240 taskset -c "$core" ./bench "$core" >"$tmp/smoke"
    awk 'NF!=8 || $2!=NR || $3!=(NR==1?200:40) || $4<=0 || $5<$4 || $6<=0 || $7<$6 || $8<0 || $8>1 {exit 1} END {if(NR!=2)exit 1}' "$tmp/smoke"
    cat "$tmp/smoke"
)
tar -czf "$dest/turn-bench.tar.gz" turn-bench
cd "$dest"
sha256sum turn-bench.tar.gz >turn-bench.sha256
cat turn-bench.sha256
