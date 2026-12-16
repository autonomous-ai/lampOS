#!/usr/bin/env bash
# The virtual lamp in ONE command: builds the lamp's parts once, then starts the lamp, its 3D page and the try-it panel.
#
#   tools/virtual-lamp.sh [--body sim|mujoco] [--camera] [--microphone] [--no-speaker] [--no-open] [--twin-port N]
#
# What it does:
#   1. Takes the lamp's parts (lamp-sim, lamp-body, lamp-control, lamp-skills) from the cache, `~/.cache/lampos-virtual/bin/<key>`, where the key
#      is a digest of the workspace, bundled skills, developer kit and models: unchanged code is never built twice.
#   2. If they are not there, builds them ONCE, in a checkout of its own (`~/.cache/lampos-virtual/src`), so changing the branch of your
#      own checkout while it builds cannot break it. The first build takes about 25 minutes on 4 jobs (lamp-control pulls in the voice
#      crate); later starts take seconds. Rust comes from rustup (https://rustup.rs): the pinned toolchain installs itself.
#   3. Runs `node tools/sim-control/examples/twin/try.js` on them: one URL, printed once; Ctrl-C stops and cleans up.
#
# A prebuilt folder skips the build: `LAMPOS_VIRTUAL_BIN=DIR tools/virtual-lamp.sh` (DIR holds lamp-sim, lamp-body, lamp-control, lamp-skills built
# for this machine). Every other argument goes to try.js (see the top of tools/sim-control/examples/twin/try.js).
# `tools/virtual-lamp.sh pair [--name NAME] [--grants a,b]` prints a fresh pairing code for a program of yours (one line: the command a real lamp takes),
# for the lamp that is running; the start prints one too. They are shown in this terminal only, never written to a file or a log.
# Linux only for now: the real lamp-body runs only there.
set -euo pipefail
export PATH="$HOME/.cargo/bin:$PATH"

here="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"   # .../os
if [ "${1:-}" = pair ]; then shift; command -v node >/dev/null 2>&1 || { echo "virtual-lamp: node is needed" >&2; exit 2; }; exec node "$here/tools/virtual-lamp/pair.mjs" "$@"; fi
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
  # HEAD is read ONCE, to a commit; the key (that commit's tree) and the build's worktree both come from that one sha, so a branch switch in
  # another terminal while this runs cannot cache build B under A's key.
  prefix="$(git -C "$here" rev-parse --show-prefix)"   # "os/" inside the monorepo, empty in a standalone checkout
  commit="$(git -C "$here" rev-parse --verify 'HEAD^{commit}' 2>/dev/null)" ||
    { echo "virtual-lamp: cannot read the build's inputs from git (is this a checkout of the lamp's repository?)" >&2; exit 2; }
  tree="$(git -C "$here" rev-parse --verify "${commit}:${prefix%/}" 2>/dev/null || git -C "$here" rev-parse --verify "${commit}^{tree}" 2>/dev/null)" ||
    { echo "virtual-lamp: cannot read the build's inputs from git (is this a checkout of the lamp's repository?)" >&2; exit 2; }
  if [ -n "$prefix" ]; then
    bundled=$(git -C "$here" ls-tree --full-tree "$commit" -- skills sdk models) || exit 2
    tree=$(printf '%s\n' "$tree" "$bundled" | git hash-object --stdin) || exit 2
  fi
  key="$(printf '%s' "$tree" | cut -c1-24)"
  if [ -n "${LAMPOS_VIRTUAL_PRINT_KEY:-}" ]; then   # (for the tests: the key, and with "commit" the commit it was made from too)
    if [ "$LAMPOS_VIRTUAL_PRINT_KEY" = commit ]; then echo "$key $commit"; else echo "$key"; fi
    exit 0
  fi
  bin="$cache/bin/$key"
  if ! have_all "$bin"; then
    echo "virtual-lamp: building the lamp's parts once (about 25 minutes the first time; do not stop it, your branch may change meanwhile)"
    mkdir -p "$cache"
    exec 9>"$cache/build.lock"
    flock 9
    if ! have_all "$bin"; then   # (a build that finished while this one waited for the lock is not repeated)
      src="$cache/src"
      if [ ! -d "$src/.git" ] && [ ! -f "$src/.git" ]; then git -C "$here" worktree add -q --detach "$src" "$commit"; else git -C "$src" checkout -q --detach "$commit"; fi
      root="$src"; [ -d "$src/os" ] && root="$src/os"
      (cd "$root" && CARGO_TARGET_DIR="$cache/target" CARGO_BUILD_JOBS="${CARGO_BUILD_JOBS:-4}" CARGO_PROFILE_RELEASE_STRIP=symbols CARGO_PROFILE_RELEASE_DEBUG=0 cargo build -q --release -p pai-sim -p pai-body -p pai-control -p pai-skills)
      mkdir -p "$bin"
      for part in lamp-sim lamp-body lamp-control lamp-skills; do cp "$cache/target/release/$part" "$bin/$part.new" && mv "$bin/$part.new" "$bin/$part"; done
      # The build folder is the big part (gigabytes); the four binaries are all that is kept.
      rm -rf "$cache/target"
    fi
    flock -u 9
  fi
fi
for part in lamp-sim lamp-body lamp-control lamp-skills; do [ -x "$bin/$part" ] || { echo "virtual-lamp: $bin/$part is missing" >&2; exit 2; }; done

# The model the page will draw: an explicit --glb PATH (or --glb=PATH) if given, else the repository's own. Only that one is checked.
glb="$here/../robots/lamp/hardware/cad/glb/lamp.glb"; explicit=""
args=("$@")
for ((i = 0; i < ${#args[@]}; i++)); do
  case "${args[i]}" in
    --glb) explicit=1; glb="${args[i+1]:-}" ;;
    --glb=*) explicit=1; glb="${args[i]#--glb=}" ;;
  esac
done
if [ ! -s "$glb" ] || head -c 40 "$glb" | grep -q "git-lfs"; then
  if [ -n "$explicit" ]; then echo "virtual-lamp: the 3D model $glb is missing or is a Git LFS pointer (git lfs pull), or give another --glb PATH" >&2
  else echo "virtual-lamp: the lamp's 3D model is a Git LFS pointer: run \`git lfs pull\` in this checkout first" >&2; fi
  exit 2
fi
# --body mujoco: the lamp's body is MuJoCo (tools/mujoco). A python with its packages and the lamp model built from the CAD are made ONCE and cached
# (`$cache/mujoco-venv-<requirements hash>`, `$cache/mujoco-model/<hash of lamp.glb, lamp.model.json, build_assets.py>`); try.js then starts the body, then lamp-sim.
# LAMPOS_VIRTUAL_MUJOCO_PY / LAMPOS_VIRTUAL_MUJOCO_XML name a python and a built lamp.xml you already have (nothing is installed or built then).
extra=()
body=sim
for ((i = 0; i < ${#args[@]}; i++)); do [ "${args[i]}" = --body ] && body="${args[i+1]:-}"; done
case "$body" in sim) ;; mujoco)
  mj="$here/tools/mujoco"
  [ -f "$mj/world/mujoco_body.py" ] && [ -f "$mj/lamp/build_assets.py" ] || { echo "virtual-lamp: --body mujoco needs tools/mujoco (world/ and lamp/) in this checkout" >&2; exit 2; }
  py="${LAMPOS_VIRTUAL_MUJOCO_PY:-}"
  if [ -z "$py" ]; then
    need python3 "install Python 3.10 or newer"
    req="$(cat "$mj/requirements.txt" "$mj/requirements-build.txt" | sha256sum | cut -c1-16)"
    venv="$cache/mujoco-venv-$req"
    if [ ! -x "$venv/bin/python" ]; then
      echo "virtual-lamp: installing MuJoCo's python packages once (about a minute)"
      mkdir -p "$cache"
      python3 -m venv "$venv.part" && "$venv.part/bin/pip" install -q -r "$mj/requirements-build.txt" && mv "$venv.part" "$venv" ||
        { rm -rf "$venv.part"; echo "virtual-lamp: could not install tools/mujoco/requirements-build.txt (needs network and python3-venv)" >&2; exit 2; }
    fi
    py="$venv/bin/python"
  fi
  xml="${LAMPOS_VIRTUAL_MUJOCO_XML:-}"
  if [ -z "$xml" ]; then
    mkey="$(cat "$glb" "$here/docs/lamp.model.json" "$mj/lamp/build_assets.py" | sha256sum | cut -c1-16)"
    model="$cache/mujoco-model/$mkey"
    if [ ! -f "$model/lamp.xml" ]; then
      echo "virtual-lamp: building the lamp model from the CAD once (seconds)"
      mkdir -p "$cache/mujoco-model"
      "$py" "$mj/lamp/build_assets.py" --out "$model.part" >/dev/null && mv "$model.part" "$model" ||
        { rm -rf "$model.part"; echo "virtual-lamp: building the MuJoCo lamp model failed (tools/mujoco/lamp/build_assets.py)" >&2; exit 2; }
    fi
    xml="$model/lamp.xml"
  fi
  extra=(--mujoco-python "$py" --mujoco-xml "$xml") ;;
*) echo "virtual-lamp: --body is sim or mujoco" >&2; exit 2 ;;
esac
echo "virtual-lamp: starting (camera and microphone stay off unless you gave --camera / --microphone)"
exec node "$here/tools/sim-control/examples/twin/try.js" --lamp-sim "$bin/lamp-sim" --bin-dir "$bin" ${extra[@]+"${extra[@]}"} "$@"
