#!/usr/bin/env bash
# The virtual lamp on this computer with no Docker and no build:
#
#     curl -fsSL https://raw.githubusercontent.com/autonomous-ai/lampOS/lamp-voice/lampOS/tools/native-sim.sh | bash
#     lampOS/tools/native-sim.sh [BUNDLE.tar.gz] [lamp-sim run options...]
#     ... | bash -s -- --from=TAG    the bundle on that release instead: a build to try, which no default ever picks
#
# With no bundle named, it fetches the one on the highest kit version's release that has this
# computer's (Linux x86_64 or macOS arm64) and checks it against the release's .sha256. The kit's door is on
# 127.0.0.1:8765: `export LAMP=127.0.0.1:8765`, then `lm hello`. For the lamp's camera, microphone
# and speaker, open the link it prints in your browser and say yes (--no-page for none of the three).
#
# The lamp's agent answers with a stand-in until you give it your relay key (`lamp-sim keys set relay`):
# then the next start fetches OpenClaw and its Node once and runs the real one, with no command or file tool.
set -euo pipefail
repo=autonomous-ai/lampOS

# Every kit version tagged, highest first. The tags, not the releases' list: that list is by date
# (an older line's release may be the newer one), comes in pages, and weighs 16 MB a page.
kit_versions() {
  local refs
  refs=$(curl -fsSL --retry 3 "https://api.github.com/repos/$repo/git/matching-refs/tags/lampos-kit-") || {
    echo "native-sim: could not read the kit versions of $repo" >&2; return 1; }
  printf '%s\n' "$refs" | grep -o 'refs/tags/lampos-kit-[0-9][0-9.]*"' | sed 's/.*lampos-kit-//; s/"$//' \
    | sort -t . -k1,1nr -k2,2nr -k3,3nr || true
}
sum_of() { { sha256sum "$1" 2>/dev/null || shasum -a 256 "$1"; } | cut -d' ' -f1; }
# get URL TO: a large download that died (a computer that slept, a reset stream) goes on from where it stopped, five tries in all.
get() {
  local url=$1 to=$2 try code
  rm -f "$to.part"
  for try in 1 2 3 4 5; do
    code=0
    curl -fsSL -C - --speed-limit 1 --speed-time 60 -o "$to.part" "$url" || code=$?
    [ "$code" != 0 ] || { mv "$to.part" "$to"; return 0; }
    case $code in 22 | 33 | 36) rm -f "$to.part" ;; esac # what is there cannot be gone on from
    [ "$try" != 5 ] || break
    echo "native-sim: the download stopped; trying again" >&2
    sleep $((try * 3))
  done
  rm -f "$to.part"
  return 1
}

# The agent's parts, once, into $cache/agent (lamp-sim looks there): Node pinned by its SHA-256 (the
# version the lamp runs) and OpenClaw by the bundle's lockfile, then lamp-mcp, tried again at each
# start until it installs.
agent_parts() {
  local from=$1/agent to=$cache/agent node=24.22.2 os sha stamp
  case $platform in
    linux-x64) os=linux-x64 sha=361718c444e49af2ca5a110c83ba6a8901143f23ab285ebbef0341f391f482a9 ;;
    macos-arm64) os=darwin-arm64 sha=aa9549349e47dffaa42dcf95d6e06ade8c4bdafc980979883b88767670df385a ;;
  esac
  stamp=$node-$(sum_of "$from/openclaw/package-lock.json")
  if [ "$(cat "$to/stamp" 2>/dev/null)" != "$stamp" ]; then
    echo "native-sim: fetching the agent, once: OpenClaw and its Node, about 900 MB in $to" >&2
    rm -rf "${to:?}" && mkdir -p "$to/node" \
      && get "https://nodejs.org/dist/v$node/node-v$node-$os.tar.gz" "$to/node.tar.gz" \
      && [ "$(sum_of "$to/node.tar.gz")" = "$sha" ] \
      && tar -C "$to/node" --strip-components=1 -xzf "$to/node.tar.gz" && rm "$to/node.tar.gz" \
      && cp "$from/openclaw/package.json" "$from/openclaw/package-lock.json" "$to/" \
      && (cd "$to" && PATH="$to/node/bin:$PATH" npm ci --ignore-scripts --no-audit --no-fund >npm.log 2>&1) \
      && printf '%s' "$stamp" > "$to/stamp" || return 1
  fi
  # lamp-mcp is Python: without it the agent still answers, but cannot say, light or look.
  [ ! -x "$to/venv/bin/lamp-mcp" ] || return 0
  if ! { python3 -m venv "$to/venv" && "$to/venv/bin/pip" install -q "$from/sdk/python" "$from/sdk/mcp"; } >"$to/pip.log" 2>&1; then
    rm -rf "$to/venv"
    echo "native-sim: the agent cannot say, light or look: it needs Python 3.10+ with venv (Ubuntu: sudo apt install python3-venv), then start again; $to/pip.log" >&2
  fi
}

# `--mujoco`: the world and its model (lamp-sim-mujoco.tar.gz, beside the bundle on its release) and a Python of its own with the pinned,
# hashed packages. Sets mujoco_world and mujoco_python; says why and returns 1 if it cannot be had.
mujoco_ready() {
  local bundle=$1 cache=$2 asset want from=
  asset=$(dirname "$bundle")/lamp-sim-mujoco.tar.gz
  case $bundle in
    "$cache"/*)
      from=$(basename "$(dirname "$bundle")")
      case $from in [0-9]*) from=lampos-kit-$from ;; esac
      from=https://github.com/$repo/releases/download/$from ;;
  esac
  if [ -n "$from" ]; then
    curl -fsSL -o "$asset.sha256" "$from/lamp-sim-mujoco.tar.gz.sha256" \
      || { echo "native-sim: could not fetch the MuJoCo world's checksum from $from" >&2; return 1; }
  fi
  [ -f "$asset.sha256" ] || { echo "native-sim: no lamp-sim-mujoco.tar.gz.sha256 beside $bundle" >&2; return 1; }
  want=$(cut -d' ' -f1 < "$asset.sha256")
  if [ -n "$from" ] && { [ ! -f "$asset" ] || [ "$(sum_of "$asset")" != "$want" ]; }; then
    echo "native-sim: downloading the MuJoCo world (about 11 MB)" >&2
    get "$from/lamp-sim-mujoco.tar.gz" "$asset" || { echo "native-sim: could not download the MuJoCo world" >&2; return 1; }
  fi
  [ -f "$asset" ] && [ "$(sum_of "$asset")" = "$want" ] || { rm -f "$asset"; echo "native-sim: the MuJoCo world does not match its .sha256" >&2; return 1; }
  rm -rf "${cache:?}/mujoco/world"
  mkdir -p "$cache/mujoco/world"
  tar -C "$cache/mujoco/world" -xzf "$asset" || return 1
  mujoco_world=$cache/mujoco/world
  local uv venv
  uv=$(command -v uv) || uv=$cache/uv/uv
  if [ ! -x "$uv" ]; then
    echo "native-sim: installing uv (https://docs.astral.sh/uv/) into $cache/uv, for the world's Python" >&2
    curl -LsSf https://astral.sh/uv/install.sh | env UV_UNMANAGED_INSTALL="$cache/uv" sh >&2 || { echo "native-sim: uv did not install" >&2; return 1; }
    uv=$cache/uv/uv
  fi
  venv=$cache/mujoco/venv-$(sum_of "$mujoco_world/requirements.lock" | cut -c1-12)
  mujoco_python=$venv/bin/python
  if [ ! -f "$venv/ready" ]; then
    echo "native-sim: setting up the world's Python and packages, once (about 40 MB, more if a Python must be fetched)" >&2
    rm -rf "${venv:?}"
    "$uv" venv --quiet --python 3.12 "$venv" >&2 \
      && VIRTUAL_ENV=$venv "$uv" pip install --quiet --require-hashes -r "$mujoco_world/requirements.lock" >&2 \
      && : > "$venv/ready" || { echo "native-sim: the world's Python packages did not install" >&2; return 1; }
  fi
}

main() { # all of it in a function: a download cut short through `curl | bash` runs nothing
case "$(uname -s)-$(uname -m)" in
  Linux-x86_64) platform=linux-x64 ;;
  Darwin-arm64) platform=macos-arm64 ;;
  *) echo "native-sim: no bundle for $(uname -s) $(uname -m); run lm sim" >&2; exit 2 ;;
esac
name=lamp-sim-$platform
cache=${XDG_CACHE_HOME:-$HOME/.cache}/lampos-sim

# A bare `--mujoco` is this script's: the physics world, set up on first use (`--mujoco SOCKET` stays lamp-sim's).
mujoco=
from_tag=
options=()
while [ $# -gt 0 ]; do
  case $1 in --from=*) from_tag=${1#--from=}; shift; continue ;; esac
  if [ "$1" = --mujoco ] && { [ $# -eq 1 ] || [ "${2#--}" != "$2" ]; }; then mujoco=yes; else options+=("$1"); fi
  shift
done
set -- ${options[@]+"${options[@]}"}

if [ "${1:-}" != "" ] && [ "${1#--}" = "$1" ]; then
  bundle=$1; shift
  [ -f "$bundle" ] || { echo "native-sim: $bundle: no such file" >&2; exit 2; }
  if [ -f "$bundle.sha256" ]; then
    [ "$(cut -d' ' -f1 < "$bundle.sha256")" = "$(sum_of "$bundle")" ] \
      || { echo "native-sim: $bundle does not match its .sha256" >&2; exit 1; }
  fi
elif [ -n "$from_tag" ]; then
  case $from_tag in *[!A-Za-z0-9._-]*) echo "native-sim: --from takes a release's tag" >&2; exit 2 ;; esac
  url=https://github.com/$repo/releases/download/$from_tag/$name.tar.gz
  bundle=$cache/$from_tag/$name.tar.gz
  mkdir -p "$cache/$from_tag"
  curl -fsSL -o "$bundle.sha256" "$url.sha256" || { echo "native-sim: release $from_tag has no $name.tar.gz" >&2; exit 1; }
  want=$(cut -d' ' -f1 < "$bundle.sha256")
  if [ ! -f "$bundle" ] || [ "$(sum_of "$bundle")" != "$want" ]; then
    echo "native-sim: downloading the virtual lamp of $from_tag" >&2
    get "$url" "$bundle" || { echo "native-sim: could not download $name.tar.gz of $from_tag" >&2; exit 1; }
    [ "$(sum_of "$bundle")" = "$want" ] \
      || { rm -f "$bundle"; echo "native-sim: $name.tar.gz does not match its .sha256" >&2; exit 1; }
  fi
else
  versions=$(kit_versions)
  mkdir -p "$cache"
  bundle=
  for version in $(printf '%s\n' "$versions" | head -n 20); do
    url=https://github.com/$repo/releases/download/lampos-kit-$version/$name.tar.gz
    # The checksum is attached with its bundle: a release with none carries no bundle.
    code=$(curl -sSL --retry 3 -o "$cache/sum" -w '%{http_code}' "$url.sha256") || code=failed
    case $code in
      200) bundle=$cache/$version/$name.tar.gz; break ;;
      404) ;;
      *) echo "native-sim: could not read lampos-kit-$version from GitHub ($code)" >&2; exit 1 ;;
    esac
  done
  [ -n "$bundle" ] || { echo "native-sim: no kit release has a bundle yet" >&2; exit 1; }
  mkdir -p "$cache/$version"
  mv "$cache/sum" "$bundle.sha256"
  want=$(cut -d' ' -f1 < "$bundle.sha256")
  if [ ! -f "$bundle" ] || [ "$(sum_of "$bundle")" != "$want" ]; then
    echo "native-sim: downloading the virtual lamp of kit $version" >&2
    get "$url" "$bundle" || { echo "native-sim: could not download $name.tar.gz of kit $version" >&2; exit 1; }
    [ "$(sum_of "$bundle")" = "$want" ] \
      || { rm -f "$bundle"; echo "native-sim: $name.tar.gz does not match its .sha256" >&2; exit 1; }
  fi
fi
mkdir -p "$cache/bin"
rm -rf "${cache:?}/bin/$name"
tar -C "$cache/bin" -xzf "$bundle"
mkdir -p -m 700 "$HOME/.lampsim"
if [ -n "$mujoco" ]; then
  if mujoco_ready "$bundle" "$cache"; then
    set -- "$@" --mujoco-world "$mujoco_world" --mujoco-python "$mujoco_python"
  else
    echo "native-sim: --mujoco is OFF for this run (above): the lamp starts with its plain body" >&2
  fi
fi
kit=--kit
page=--page # the browser as the lamp's camera, microphone and speaker; lamp-sim prints its link
for _ in "$@"; do
  option=$1; shift
  case $option in
    --no-page) page=; continue ;; # this script's own, not lamp-sim's
    --kit | --kit=*) kit= ;;
    --page | --page=* | --page-audio | --microphone | --camera | --camera=*) page= ;;
  esac
  set -- "$@" "$option"
done
[ -t 0 ] || exec </dev/null # piped from curl: the lamp reads nothing of it
# A bundle with the forwarder has the agent; with no relay key lamp-sim says so and stands in.
agent=
if [ -x "$cache/bin/$name/lamp-forwarder" ]; then
  agent=--agent
  # voice-keys names which keys are set, never a value.
  if "$cache/bin/$name/lamp-sim" voice-keys 2>/dev/null | grep -q '^relay\.key: set'; then
    agent_parts "$cache/bin/$name" || echo "native-sim: the agent could not be fetched ($cache/agent/npm.log); the stand-in answers" >&2
  fi
fi
exec "$cache/bin/$name/lamp-sim" run "$HOME/.lampsim/native" ${kit:+"$kit"} ${page:+"$page"} ${agent:+"$agent"} "$@"
}

main "$@"
