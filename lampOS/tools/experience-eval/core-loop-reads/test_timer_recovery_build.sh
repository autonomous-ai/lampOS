#!/bin/bash
# Host-only admission and failed-build controls; no device or artifact execution.
set -euo pipefail
[[ $# == 1 && $1 =~ ^[0-9a-f]{40}$ ]] || exit 64
source_commit=$1
here=$(cd "$(dirname "$0")" && pwd -P)
builder=$here/build-timer-recovery.sh
test_root=$(mktemp -d "${TMPDIR:-/tmp}/timer-builder-test.XXXXXX")
trap 'rm -rf "$test_root"' EXIT
test_root=$(cd "$test_root" && pwd -P)

refused() {
  local expected=$1
  shift
  if "$builder" "$@" > "$test_root/stdout" 2> "$test_root/stderr"; then
    echo 'unexpected build admission' >&2; exit 1
  else
    [[ $? == "$expected" ]] || { echo 'unexpected refusal code' >&2; exit 1; }
  fi
}
refused 64 short "$test_root/short"
refused 64 "$source_commit" relative-output
refused 64 "$source_commit" "$test_root/missing" extra
mkdir "$test_root/existing"
printf 'kept\n' > "$test_root/existing/kept"
refused 64 "$source_commit" "$test_root/existing"
[[ $(cat "$test_root/existing/kept") == kept ]]
ln -s "$test_root/existing" "$test_root/linked"
refused 64 "$source_commit" "$test_root/linked"
refused 64 "$source_commit" "$here/unused-artifact"
[[ ! -e $test_root/short && ! -e $test_root/missing && ! -e $here/unused-artifact ]]
echo 'PASS 6 admission controls'

mkdir "$test_root/bin" "$test_root/scratch"
cat > "$test_root/bin/cargo" <<'FAILING_CARGO'
#!/bin/sh
[ -f Cargo.toml ] && [ -f Cargo.lock ] && [ -f crates/schedule/examples/recovery_timer.rs ] && [ -f crates/schedule/examples/recovery_timer/preparation.rs ] || exit 74
echo 'injected compile failure'
exit 73
FAILING_CARGO
chmod 0700 "$test_root/bin/cargo"
if (cd "$here" && PATH="$test_root/bin:$PATH" TMPDIR="$test_root/scratch" \
  "$builder" "$source_commit" "$test_root/failed" \
  > "$test_root/stdout" 2> "$test_root/stderr"); then
  echo 'injected failure reported success' >&2; exit 1
else
  [[ $? == 73 ]] || { cat "$test_root/stderr" >&2; exit 1; }
fi
[[ ! -e $test_root/failed/READY && ! -e $test_root/failed/MANIFEST && ! -e $test_root/failed/recovery-timer ]]
[[ $(cat "$test_root/failed/build.log") == 'injected compile failure' ]]
[[ -f $test_root/failed/RUSTC && -f $test_root/failed/ZIG ]]
shopt -s nullglob dotglob
leftovers=("$test_root/scratch/"*)
[[ ${#leftovers[@]} == 0 ]]
echo 'PASS nested invocation archives source, retains failed-build diagnostics and removes temporary source/target'
