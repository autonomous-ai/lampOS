#!/usr/bin/env bash
# The virtual lamp in ONE command: builds the lamp's parts once, then starts the lamp, its 3D page and the try-it panel.
#
#   tools/virtual-lamp.sh [--camera] [--microphone] [--no-speaker] [--no-open] [--twin-port N]
#
# What it does:
#   1. Takes the lamp's parts (lamp-sim, lamp-body, lamp-control, lamp-skills) from the cache, `~/.cache/lampos-virtual/bin/<key>`, where the key
#      is the commit of this checkout's `lampOS/crates` and its lock file: unchanged code is never built twice.
#   2. If they are not there, builds them ONCE, in a checkout of its own (`~/.cache/lampos-virtual/src`), so changing the branch of your
#      own checkout while it builds cannot break it. The first build takes about 25 minutes on 4 jobs (lamp-control pulls in the voice
#      crate); later starts take seconds. Rust comes from rustup (https://rustup.rs): the pinned toolchain installs itself.
#   3. Runs `node sdk/js/examples/twin/try.js` on them: one URL, printed once; Ctrl-C stops and cleans up.
#
# A prebuilt folder skips the build: `LAMPOS_VIRTUAL_BIN=DIR tools/virtual-lamp.sh` (DIR holds lamp-sim, lamp-body, lamp-control, lamp-skills built
# for this machine). Every other argument goes to try.js (see the top of sdk/js/examples/twin/try.js).
# Linux only for now: the real lamp-body runs only there.
set -euo pipefail
export PATH="$HOME/.cargo/bin:$PATH"

here="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"   # .../lampOS
cache="${LAMPOS_VIRTUAL_CACHE:-$HOME/.cache/lampos-virtual}"
need() { command -v "$1" >/dev/null 2>&1 || { echo "virtual-lamp: $1 is needed: $2" >&2; exit 2; }; }
need node "install Node.js 20 or newer (https://nodejs.org)"
[ "$(uname -s)" = Linux ] || { echo "virtual-lamp: Linux only for now (the real lamp-body runs only there)" >&2; exit 2; }

have_all() { for part in lamp-sim lamp-body lamp-control lamp-skills; do [ -x "$1/$part" ] || return 1; done; }
bin="${LAMPOS_VIRTUAL_BIN:-}"
if [ -z "$bin" ]; then
  need cargo "install Rust with rustup (https://rustup.rs), then open a new terminal"
  need git "install git"
  # The key is the commit's tree of the whole lampOS folder: the crates embed files from all over it (include_str!/include_bytes! from deploy/,
  # fixtures/, skills/, docs/ ...), plus vendor/, third_party/, the lock, the toolchain pin and the cargo config, so any change rebuilds and the same
  # commit still starts in seconds. (It was the crates and the lock only, so a change anywhere else reused a stale build.)
  prefix="$(git -C "$here" rev-parse --show-prefix)"   # "lampOS/" inside the monorepo, empty in a standalone checkout
  tree="$(git -C "$here" rev-parse -q --verify "${prefix:+HEAD:${prefix%/}}" 2>/dev/null || git -C "$here" rev-parse -q --verify 'HEAD^{tree}' 2>/dev/null)" ||
    { echo "virtual-lamp: cannot read the build's inputs from git (is this a checkout of the lamp's repository?)" >&2; exit 2; }
  key="$(printf '%s' "$tree" | cut -c1-24)"
  [ -z "${LAMPOS_VIRTUAL_PRINT_KEY:-}" ] || { echo "$key"; exit 0; }
  bin="$cache/bin/$key"
  if ! have_all "$bin"; then
    commit="$(git -C "$here" rev-parse HEAD)"
    echo "virtual-lamp: building the lamp's parts once (about 25 minutes the first time; do not stop it, your branch may change meanwhile)"
    mkdir -p "$cache"
    exec 9>"$cache/build.lock"
    flock 9
    if ! have_all "$bin"; then   # (a build that finished while this one waited for the lock is not repeated)
      src="$cache/src"
      if [ ! -d "$src/.git" ] && [ ! -f "$src/.git" ]; then git -C "$here" worktree add -q --detach "$src" "$commit"; else git -C "$src" checkout -q --detach "$commit"; fi
      root="$src"; [ -d "$src/lampOS" ] && root="$src/lampOS"
      (cd "$root" && CARGO_TARGET_DIR="$cache/target" CARGO_BUILD_JOBS="${CARGO_BUILD_JOBS:-4}" CARGO_PROFILE_RELEASE_STRIP=symbols CARGO_PROFILE_RELEASE_DEBUG=0 cargo build -q --release -p lamp-sim -p lamp-body -p lamp-control -p lamp-skills)
      mkdir -p "$bin"
      for part in lamp-sim lamp-body lamp-control lamp-skills; do cp "$cache/target/release/$part" "$bin/$part.new" && mv "$bin/$part.new" "$bin/$part"; done
      # The build folder is the big part (gigabytes); the four binaries are all that is kept.
      rm -rf "$cache/target"
    fi
    flock -u 9
  fi
fi
for part in lamp-sim lamp-body lamp-control lamp-skills; do [ -x "$bin/$part" ] || { echo "virtual-lamp: $bin/$part is missing" >&2; exit 2; }; done

if [ ! -s "$here/../robots/lamp/hardware/cad/glb/lamp.glb" ] || head -c 40 "$here/../robots/lamp/hardware/cad/glb/lamp.glb" | grep -q "git-lfs"; then
  echo "virtual-lamp: the lamp's 3D model is a Git LFS pointer: run \`git lfs pull\` in this checkout first" >&2; exit 2
fi
echo "virtual-lamp: starting (camera and microphone stay off unless you gave --camera / --microphone)"
exec node "$here/sdk/js/examples/twin/try.js" --lamp-sim "$bin/lamp-sim" --bin-dir "$bin" "$@"
