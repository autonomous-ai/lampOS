#!/bin/bash
# Build the reviewed example from a source-only snapshot into a new local artifact directory.
set -euo pipefail
umask 077

[[ $# == 2 && $1 =~ ^[0-9a-f]{40}$ && $2 == /* ]] || {
  echo 'usage: build-voice-readiness.sh SOURCE_COMMIT ABSOLUTE_NEW_OUTPUT_DIR' >&2; exit 64;
}
source_commit=$1
repo=$(git rev-parse --show-toplevel)
repo=$(cd "$repo" && pwd -P)
parent=$(cd "$(dirname "$2")" && pwd -P)
name=$(basename "$2")
[[ $name != . && $name != .. ]] || exit 64
out=$parent/$name
case "$out" in "$repo"|"$repo"/*) echo 'output must be outside the source worktree' >&2; exit 64;; esac
[[ ! -e $out && ! -L $out ]] || { echo 'output already exists' >&2; exit 64; }
git cat-file -e "$source_commit:lampOS/crates/health/examples/recovery_voice.rs"
source_tree=$(git rev-parse "$source_commit:lampOS")
builder_sha=$(shasum -a 256 < "$0" | cut -d ' ' -f 1)
mkdir "$out"
scratch=$(mktemp -d "${TMPDIR:-/tmp}/voice-readiness-build.XXXXXX")
cleanup() { rm -rf "$scratch"; }
trap cleanup EXIT
src=$scratch/source
mkdir "$src"
git archive "$source_commit:lampOS" | tar -xf - -C "$src"

(
  cd "$src"
  # The archived rust-toolchain.toml selects the compiler, independent of the caller's override.
  unset RUSTUP_TOOLCHAIN RUSTFLAGS CARGO_ENCODED_RUSTFLAGS
  sysroot=$(rustc --print sysroot)
  host=$(rustc -vV | sed -n 's/^host: //p')
  linker=$sysroot/lib/rustlib/$host/bin/rust-lld
  [[ -x $linker ]] || { echo 'the pinned toolchain needs rust-lld' >&2; exit 1; }
  rustc --version > "$out/RUSTC"
  export CARGO_TARGET_AARCH64_UNKNOWN_LINUX_MUSL_LINKER=$linker
  export CARGO_TARGET_DIR=$scratch/target
  export CARGO_ENCODED_RUSTFLAGS="--remap-path-prefix=$src=/source/lampOS"
  cargo build -q --locked --release --target aarch64-unknown-linux-musl \
    -p lamp-health --example recovery_voice > "$out/build.log" 2>&1
)
binary=$scratch/target/aarch64-unknown-linux-musl/release/examples/recovery_voice
description=$(file -b "$binary")
[[ $description == *'ELF 64-bit LSB'* && $description == *'ARM aarch64'* && $description == *'statically linked'* ]] || {
  echo 'the artifact is not the expected static ARM64 ELF' >&2; exit 1;
}
cp "$binary" "$out/recovery-voice"
chmod 0555 "$out/recovery-voice"
digest=$(shasum -a 256 < "$out/recovery-voice" | cut -d ' ' -f 1)
bytes=$(wc -c < "$out/recovery-voice" | tr -d ' ')
{
  echo 'format=1'
  echo "source_commit=$source_commit"
  echo "source_tree=$source_tree"
  echo 'target=aarch64-unknown-linux-musl'
  echo "builder_sha256=$builder_sha"
  echo "binary_sha256=$digest"
  echo "binary_bytes=$bytes"
} > "$out/MANIFEST"
chmod 0444 "$out/MANIFEST" "$out/RUSTC"
printf 'READY %s\n' "$digest" > "$out/READY"
chmod 0444 "$out/READY"
printf 'READY source=%s sha256=%s bytes=%s\n' "$source_commit" "$digest" "$bytes"
