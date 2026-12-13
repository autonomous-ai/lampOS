#!/bin/bash
# Build the timer example from one committed source tree into a new local directory.
set -euo pipefail
umask 077

[[ $# == 2 && $1 =~ ^[0-9a-f]{40}$ && $2 == /* ]] || {
  echo 'usage: build-timer-recovery.sh SOURCE_COMMIT ABSOLUTE_NEW_OUTPUT_DIR' >&2; exit 64;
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
git cat-file -e "$source_commit:lampOS/crates/schedule/examples/recovery_timer.rs"
git cat-file -e "$source_commit:lampOS/crates/schedule/examples/recovery_timer/restoration.rs"
git cat-file -e "$source_commit:lampOS/crates/schedule/examples/recovery_timer/preparation.rs"
source_tree=$(git rev-parse "$source_commit:lampOS")
builder_sha=$(shasum -a 256 < "$0" | cut -d ' ' -f 1)
zig_path=$(command -v zig)
[[ $zig_path == /* && -x $zig_path ]] || { echo 'an absolute Zig executable is required' >&2; exit 64; }
mkdir "$out"
scratch=$(mktemp -d "${TMPDIR:-/tmp}/timer-recovery-build.XXXXXX")
cleanup() { rm -rf "$scratch"; }
trap cleanup EXIT
src=$scratch/source
mkdir "$src"
git -C "$repo" archive "$source_commit:lampOS" | tar -xf - -C "$src"

# cc-rs supplies Rust's target spelling; Zig uses its own triple spelling.
cat > "$scratch/cc" <<'CC_WRAPPER'
#!/bin/bash
args=()
for arg in "$@"; do
  case "$arg" in
    --target=aarch64-unknown-linux-musl) arg=--target=aarch64-linux-musl ;;
  esac
  args+=("$arg")
done
exec "$CORE_TIMER_ZIG" cc -target aarch64-linux-musl \
  "-ffile-prefix-map=$CORE_TIMER_SOURCE=/source/lampOS" \
  "-ffile-prefix-map=$CORE_TIMER_CARGO_HOME=/cargo" "${args[@]}"
CC_WRAPPER
cat > "$scratch/ar" <<'AR_WRAPPER'
#!/bin/sh
exec "$CORE_TIMER_ZIG" ar "$@"
AR_WRAPPER
chmod 0700 "$scratch/cc" "$scratch/ar"
(
  cd "$src"
  # Use the archived toolchain and actual ARM64 musl C objects for bundled SQLite.
  unset RUSTUP_TOOLCHAIN RUSTFLAGS CARGO_ENCODED_RUSTFLAGS CFLAGS CPPFLAGS ARFLAGS
  sysroot=$(rustc --print sysroot)
  host=$(rustc -vV | sed -n 's/^host: //p')
  linker=$sysroot/lib/rustlib/$host/bin/rust-lld
  [[ -x $linker ]] || { echo 'the pinned toolchain needs rust-lld' >&2; exit 1; }
  rustc --version > "$out/RUSTC"
  "$zig_path" version > "$out/ZIG"
  cargo_home=$(cd "${CARGO_HOME:-$HOME/.cargo}" && pwd -P)
  export CARGO_HOME=$cargo_home
  export CORE_TIMER_ZIG=$zig_path
  export CORE_TIMER_SOURCE=$src
  export CORE_TIMER_CARGO_HOME=$cargo_home
  export CC_aarch64_unknown_linux_musl=$scratch/cc
  export AR_aarch64_unknown_linux_musl=$scratch/ar
  unset CFLAGS_aarch64_unknown_linux_musl
  export CARGO_TARGET_AARCH64_UNKNOWN_LINUX_MUSL_LINKER=$linker
  export CARGO_TARGET_DIR=$scratch/target
  CARGO_ENCODED_RUSTFLAGS=$(printf '%s\037%s' \
    "--remap-path-prefix=$src=/source/lampOS" "--remap-path-prefix=$cargo_home=/cargo")
  export CARGO_ENCODED_RUSTFLAGS
  cargo build -q --locked --release --target aarch64-unknown-linux-musl \
    -p lamp-schedule --example recovery_timer > "$out/build.log" 2>&1
)
binary=$scratch/target/aarch64-unknown-linux-musl/release/examples/recovery_timer
description=$(file -b "$binary")
[[ $description == *'ELF 64-bit LSB'* && $description == *'ARM aarch64'* && $description == *'statically linked'* ]] || {
  echo 'the artifact is not the expected static ARM64 ELF' >&2; exit 1;
}
cp "$binary" "$out/recovery-timer"
chmod 0555 "$out/recovery-timer"
digest=$(shasum -a 256 < "$out/recovery-timer" | cut -d ' ' -f 1)
bytes=$(wc -c < "$out/recovery-timer" | tr -d ' ')
{
  echo 'format=1'
  echo "source_commit=$source_commit"
  echo "source_tree=$source_tree"
  echo 'target=aarch64-unknown-linux-musl'
  echo "builder_sha256=$builder_sha"
  echo "binary_sha256=$digest"
  echo "binary_bytes=$bytes"
} > "$out/MANIFEST"
chmod 0444 "$out/MANIFEST" "$out/RUSTC" "$out/ZIG"
printf 'READY %s\n' "$digest" > "$out/READY"
chmod 0444 "$out/READY"
printf 'READY source=%s sha256=%s bytes=%s\n' "$source_commit" "$digest" "$bytes"
