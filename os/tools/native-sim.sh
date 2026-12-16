#!/usr/bin/env bash
# The virtual lamp on this computer with no Docker and no build:
#
#     curl -fsSL https://raw.githubusercontent.com/autonomous-ai/physical-ai/main/os/tools/native-sim.sh | bash
#     os/tools/native-sim.sh [BUNDLE.tar.gz] [lamp-sim run options...]
#     ... | bash -s -- --from=TAG    the bundle on that exact release, without listing tags
#
# With no bundle named, it fetches the one on the highest kit version's release that has this
# computer's (Linux x86_64 or macOS arm64) and checks it against the release's .sha256. The kit's door is on
# 127.0.0.1:8765: `export ROBOT=127.0.0.1:8765`, then `pai hello`. For the lamp's camera, microphone
# and speaker, open the link it prints in your browser and say yes (--no-page for none of the three).
#
# The lamp's agent answers with a stand-in until you give it your relay key (`PAI_RELAY_KEY=...` in a .env beside where you start it; an older bundle's lamp-sim reads no .env: `lamp-sim keys set relay`):
# then the next start fetches OpenClaw and its Node once and runs the real one, with no command or file tool.
set -euo pipefail
repo=autonomous-ai/physical-ai

# Every kit version tagged, highest first. The tags, not the releases' list: that list is by date
# (an older line's release may be the newer one), comes in pages, and weighs 16 MB a page.
kit_versions() {
  local refs
  refs=$(curl -fsSL --retry 3 "https://api.github.com/repos/$repo/git/matching-refs/tags/physical-ai-sdk-") || {
    echo "native-sim: cannot list kit versions. For the published simulator, append -s -- --from=lampos-kit-0.1.106 to bash" >&2; return 1; }
  # Compare the release components numerically, then final before rc, then rc number.
  printf '%s\n' "$refs" | grep -Eo 'refs/tags/physical-ai-sdk-[0-9]+\.[0-9]+\.[0-9]+(rc[0-9]+)?"' \
    | sed 's/.*physical-ai-sdk-//; s/"$//' \
    | awk -F '[.]|rc' '{print $1, $2, $3, (NF == 3), ($4 + 0), $0}' \
    | sort -k1,1nr -k2,2nr -k3,3nr -k4,4nr -k5,5nr | cut -d' ' -f6 || true
}
sum_of() { { sha256sum "$1" 2>/dev/null || shasum -a 256 "$1"; } | cut -d' ' -f1; }
# private_folders DIR: the lamp's body keeps its locks under DIR and refuses any folder from there up that group or others can
# write, or that another user owns. Said before the download, with a fix that is on every PATH.
private_folders() {
  local folder mode owner
  folder=$(cd "$1" && pwd -P)
  while :; do
    read -r mode owner < <(stat -c '%a %u' "$folder") || return 0
    if [ "$owner" != 0 ] && [ "$owner" != "$(id -u)" ]; then
      echo "native-sim: the full virtual lamp needs folders that are yours alone, and $folder is another user's. Run pai sim instead, or run this with a HOME of your own" >&2
      return 1
    elif [ $(( 8#$mode & 8#22 )) -ne 0 ]; then
      if [ "$owner" = 0 ]; then
        echo "native-sim: the full virtual lamp needs folders only you can write, and everyone can write $folder. Run pai sim instead, or run this with a HOME outside it" >&2
      else
        echo "native-sim: the full virtual lamp needs folders only you can write, and others can write $folder. Fix it with: chmod go-w '$folder'  (or run pai sim instead)" >&2
      fi
      return 1
    fi
    [ "$folder" != / ] || return 0
    folder=$(dirname "$folder")
  done
}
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

# The version of Node and of OpenClaw's tree the bundle at $1/agent asks for.
node=24.22.2
agent_stamp() { echo "$node-$(sum_of "$1/openclaw/package-lock.json")"; }
# The sum of the bundle's pinned python packages (requirements.lock), or `unpinned` for a bundle from before it.
lock_stamp() { if [ -f "$1/requirements.lock" ]; then sum_of "$1/requirements.lock"; else echo unpinned; fi; }
# Whether the agent is installed as this bundle asks: OpenClaw (its own stamp, so a lock bump never refetches 900 MB) and the python packages.
agent_in() {
  [ -x "$cache/agent/node_modules/.bin/openclaw" ] && [ "$(cat "$cache/agent/stamp" 2>/dev/null)" = "$(agent_stamp "$1/agent")" ] \
    && [ -x "$cache/agent/venv/bin/lamp-mcp" ] && [ "$(cat "$cache/agent/venv/lock.sha" 2>/dev/null)" = "$(lock_stamp "$1/agent")" ]
}

# uv, for a Python of our own: the one on PATH, or one installed into $cache/uv. Sets uv.
get_uv() {
  uv=$(command -v uv) || uv=$cache/uv/uv
  [ ! -x "$uv" ] || return 0
  echo "native-sim: installing uv (https://docs.astral.sh/uv/) into $cache/uv, for $1" >&2
  curl -LsSf https://astral.sh/uv/install.sh | env UV_UNMANAGED_INSTALL="$cache/uv" sh >>"${log:-/dev/stderr}" 2>&1 || { echo "native-sim: uv did not install" >&2; return 1; }
  uv=$cache/uv/uv
}

# The agent's venv at $1. Its packages need Python 3.10 or newer (a Mac's own python3 is 3.9): the first such one here that can make a
# venv, else a 3.12 that uv fetches. NATIVE_SIM_PYTHONS is the test's.
agent_venv() {
  local py uv
  for py in ${NATIVE_SIM_PYTHONS:-python3 python3.13 python3.12 python3.11 python3.10 /opt/homebrew/bin/python3 /usr/local/bin/python3}; do
    "$py" -c 'import sys, venv, ensurepip; sys.exit(sys.version_info < (3, 10))' >/dev/null 2>&1 || continue
    "$py" -m venv "$1"
    return
  done
  get_uv "the agent's Python" && "$uv" venv --quiet --seed --python 3.12 "$1"
}

# The agent's parts, once, into $cache/agent (lamp-sim looks there): Node pinned by its SHA-256 (the
# version the lamp runs) and OpenClaw by the bundle's lockfile, then lamp-mcp, tried again at each
# start until it installs.
agent_parts() {
  local from=$1/agent to=$cache/agent os sha stamp want
  case $platform in
    linux-x64) os=linux-x64 sha=361718c444e49af2ca5a110c83ba6a8901143f23ab285ebbef0341f391f482a9 ;;
    macos-arm64) os=darwin-arm64 sha=aa9549349e47dffaa42dcf95d6e06ade8c4bdafc980979883b88767670df385a ;;
  esac
  stamp=$(agent_stamp "$from")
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
  # lamp-mcp is Python: without it the agent still answers, but cannot use lamp tools. Its packages are the pinned, hashed ones of
  # the bundle's requirements.lock (nothing else is fetched: the two SDK folders are built with the setuptools in that lock); a bundle
  # from before the lock has the old, unpinned install, said. The venv is stamped with the lock's sum, so a venv of another lock, or
  # of none, is made again, and a failed one is tried again at each start.
  want=$(lock_stamp "$from")
  [ ! -x "$to/venv/bin/lamp-mcp" ] || [ "$(cat "$to/venv/lock.sha" 2>/dev/null)" != "$want" ] || return 0
  rm -rf "${to:?}/venv"
  if [ "$want" = unpinned ]; then
    echo "native-sim: this bundle predates the pinned agent packages (no agent/requirements.lock): they are installed as the bundle's SDK folders ask, unpinned" >&2
  fi
  if ! { agent_venv "$to/venv" \
    && if [ "$want" = unpinned ]; then
      "$to/venv/bin/pip" install -q "$from/sdk/python" "$from/sdk/mcp"
    else
      "$to/venv/bin/pip" install -q --require-hashes -r "$from/requirements.lock" \
        && "$to/venv/bin/pip" install -q --no-deps --no-build-isolation "$from/sdk/python" "$from/sdk/mcp"
    fi \
    && printf '%s' "$want" > "$to/venv/lock.sha"; } >"$to/pip.log" 2>&1; then
    rm -rf "${to:?}/venv"
    echo "native-sim: the agent cannot use lamp tools: its python packages did not install; the reason is in $to/pip.log, and the next start tries again" >&2
  fi
}

# A line for the person: on the terminal, and in the log.
tell() {
  echo "$1" >&3
  [ -z "${log:-}" ] || echo "$1" >&2
}

# The release a downloaded bundle came from (nothing for a bundle given as a file).
release_of() {
  local from
  case $1 in
    "$2"/*)
      from=$(basename "$(dirname "$1")")
      case $from in [0-9]*) from=physical-ai-sdk-$from ;; esac
      echo "https://github.com/$repo/releases/download/$from" ;;
  esac
}

# extra PART WHAT: a heavier part of the lamp, its own download beside the bundle (lamp-sim-PART-OS.tar.gz), unpacked into the bundle's folder.
extra() {
  local asset=lamp-sim-$1-$platform file from want
  file=$(dirname "$bundle")/$asset.tar.gz
  from=$(release_of "$bundle" "$cache")
  if [ -n "$from" ]; then
    curl -fsSL --retry 3 -o "$file.sha256" "$from/$asset.tar.gz.sha256" \
      || { tell "native-sim: no $asset on this release: $2 is not in this run"; return 1; }
  fi
  [ -f "$file.sha256" ] || { tell "native-sim: no $asset.tar.gz beside $bundle: $2 is not in this run"; return 1; }
  want=$(cut -d' ' -f1 < "$file.sha256")
  if [ -n "$from" ] && { [ ! -f "$file" ] || [ "$(sum_of "$file")" != "$want" ]; }; then
    echo "native-sim: downloading $2" >&2
    get "$from/$asset.tar.gz" "$file" || { tell "native-sim: could not download $asset: $2 is not in this run"; return 1; }
  fi
  [ -f "$file" ] && [ "$(sum_of "$file")" = "$want" ] \
    || { rm -f "$file"; tell "native-sim: $asset does not match its .sha256: $2 is not in this run"; return 1; }
  tar -C "$cache/bin/$name" -xzf "$file"
}

# `--mujoco`: the world and its model (lamp-sim-mujoco.tar.gz, beside the bundle on its release) and a Python of its own with the pinned,
# hashed packages. Sets mujoco_world and mujoco_python; says why and returns 1 if it cannot be had.
mujoco_ready() {
  local bundle=$1 cache=$2 asset want from
  asset=$(dirname "$bundle")/lamp-sim-mujoco.tar.gz
  from=$(release_of "$bundle" "$cache")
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
  get_uv "the world's Python" || return 1
  venv=$cache/mujoco/venv-$(sum_of "$mujoco_world/requirements.lock" | cut -c1-12)
  mujoco_python=$venv/bin/python
  if [ ! -f "$venv/ready" ]; then
    echo "native-sim: setting up the world's Python and packages, once (about 40 MB, more if a Python must be fetched)" >&2
    rm -rf "${venv:?}"
    "$uv" venv --quiet --python 3.12 "$venv" >>"${log:-/dev/stderr}" 2>&1 \
      && VIRTUAL_ENV=$venv "$uv" pip install --quiet --require-hashes -r "$mujoco_world/requirements.lock" >>"${log:-/dev/stderr}" 2>&1 \
      && : > "$venv/ready" || { echo "native-sim: the world's Python packages did not install" >&2; return 1; }
  fi
}

main() { # all of it in a function: a download cut short through `curl | bash` runs nothing
case "$(uname -s)-$(uname -m)" in
  Linux-x86_64) platform=linux-x64 ;;
  Darwin-arm64) platform=macos-arm64 ;;
  *) echo "native-sim: no bundle for $(uname -s) $(uname -m); Physical Skills need Apple silicon or x86-64 Linux. Use pai sim for SDK lessons only." >&2; exit 2 ;;
esac
name=lamp-sim-$platform
cache=${XDG_CACHE_HOME:-$HOME/.cache}/lampos-sim

# A bare `--mujoco` is this script's: the physics world, set up on first use (`--mujoco SOCKET` stays lamp-sim's).
full= # `--full`: also the MuJoCo body, memory, the policy and (lamp-sim's) real faces, whose two models it fetches once (5 MB)
mujoco=
from_tag=
options=()
while [ $# -gt 0 ]; do
  case $1 in --from=*) from_tag=${1#--from=}; shift; continue ;; --full) full=yes mujoco=yes; shift; continue ;; esac
  if [ "$1" = --mujoco ] && { [ $# -eq 1 ] || [ "${2#--}" != "$2" ]; }; then mujoco=yes; else options+=("$1"); fi
  shift
done
set -- ${options[@]+"${options[@]}"}
# The terminal says only what a person needs; everything else goes to the lamp's log (`--verbose` prints it all instead).
echo "native-sim: starting the simulated lamp (a first start downloads it)…" >&2
dir=$HOME/.lampsim/native
mkdir -p -m 700 "$HOME/.lampsim" "$dir"
log=$dir/sim.log
[ ! -f "$log" ] || mv "$log" "$log.old"
for _ in "$@"; do
  option=$1; shift
  if [ "$option" = --verbose ]; then log=; else set -- "$@" "$option"; fi
done
exec 3>&2
if [ -n "$log" ]; then
  : >"$log"
  chmod 600 "$log"
  exec 2>>"$log"
  # An end before lamp-sim takes over is one line on the terminal.
  trap 'status=$?; [ $status = 0 ] || { last=$(tail -n 1 "$log"); echo "native-sim: the lamp did not start: ${last#native-sim: } (log: $log)" >&3; }' EXIT
fi

[ "$platform" != linux-x64 ] || private_folders "$dir" || exit 1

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
  # The last pre-rename bundle supports Physical Skills. Try it only after
  # every newer candidate lacks the platform checksum, never on a network error.
  for tag in $(printf '%s\n' "$versions" | head -n 20 | sed '/^$/d; s/^/physical-ai-sdk-/') lampos-kit-0.1.106; do
    url=https://github.com/$repo/releases/download/$tag/$name.tar.gz
    # The checksum is attached with its bundle: a release with none carries no bundle.
    code=$(curl -sSL --retry 3 -o "$cache/sum" -w '%{http_code}' "$url.sha256") || code=failed
    case $code in
      200) bundle=$cache/$tag/$name.tar.gz; break ;;
      404) ;;
      *) echo "native-sim: could not read $tag from GitHub ($code)" >&2; exit 1 ;;
    esac
  done
  [ -n "$bundle" ] || { echo "native-sim: no kit release has a bundle yet" >&2; exit 1; }
  mkdir -p "$cache/$tag"
  mv "$cache/sum" "$bundle.sha256"
  want=$(cut -d' ' -f1 < "$bundle.sha256")
  if [ ! -f "$bundle" ] || [ "$(sum_of "$bundle")" != "$want" ]; then
    echo "native-sim: downloading the virtual lamp of $tag" >&2
    get "$url" "$bundle" || { echo "native-sim: could not download $name.tar.gz of $tag" >&2; exit 1; }
    [ "$(sum_of "$bundle")" = "$want" ] \
      || { rm -f "$bundle"; echo "native-sim: $name.tar.gz does not match its .sha256" >&2; exit 1; }
  fi
fi
mkdir -p "$cache/bin"
rm -rf "${cache:?}/bin/$name"
tar -C "$cache/bin" -xzf "$bundle"
sim="$cache/bin/$name/pai-sim"
relay_var=PAI_RELAY_KEY
if [ ! -x "$sim" ]; then
  sim="$cache/bin/$name/lamp-sim"
  relay_var=LAMP_RELAY_KEY
fi
if [ "$(basename "$(dirname "$bundle")")" = lampos-kit-0.1.106 ]; then
  tell "Using the 0.1.106 virtual lamp. For pai, replace LAMP with ROBOT in the export line it prints."
fi
ears="$cache/bin/$name/pai-ears"
[ -x "$ears" ] || ears="$cache/bin/$name/lamp-ears"
if [ "$platform" = linux-x64 ] && [ -x "$ears" ] && command -v ldd >/dev/null; then
  if ldd "$ears" 2>&1 | grep -F 'libasound.so.2 => not found' >/dev/null; then
    echo "native-sim: missing libasound.so.2. Install libasound2 on Debian 12 or libasound2t64 on Ubuntu 24.04." >&2
    exit 1
  fi
fi
[ -x "$sim" ] || { echo "native-sim: no simulator executable in $name" >&2; exit 1; }
if [ -n "$mujoco" ]; then
  if mujoco_ready "$bundle" "$cache"; then
    set -- "$@" --mujoco-world "$mujoco_world" --mujoco-python "$mujoco_python"
  else
    tell "native-sim: --mujoco is OFF for this run${log:+ (why: $log)}: the lamp starts with its plain body"
  fi
fi
kit=--kit
page=--page # the browser as the lamp's camera, microphone and speaker; lamp-sim prints its link
mic= # the person gave a microphone of their own choosing
for _ in "$@"; do
  option=$1; shift
  case $option in --page | --page=* | --page-audio) mic=yes ;; --microphone) [ "$(uname -s)" != Linux ] || mic=yes ;; esac
  case $option in
    --no-page) page=; continue ;; # this script's own, not lamp-sim's
    --kit | --kit=*) kit= ;;
    --page | --page=* | --page-audio | --microphone | --camera | --camera=*) page= ;;
  esac
  set -- "$@" "$option"
done
if [ -n "$full" ] && extra full "memory and the policy (about 13 MB)"; then
  set -- "$@" --full
fi
[ -t 0 ] || exec </dev/null # piped from curl: the lamp reads nothing of it
# Talking: with a relay key, the lamp's real voice (its own download) and, in the background so it never delays the start, the agent.
# A bundle with the forwarder has the agent; with no relay key lamp-sim stands in.
agent=
voice=
if [ -x "$cache/bin/$name/lamp-forwarder" ]; then
  agent=--agent
  # voice-keys names which keys are set, never a value.
  have=$("$sim" voice-keys 2>/dev/null || true)
  if printf '%s\n' "$have" | grep -q '^relay\.key: set'; then
    if [ -n "$page$mic" ] && extra voice "the lamp's voice, which hears you and answers (about 23 MB)"; then
      voice=--real-voice=second
    fi
    rm -f "$cache/agent.fetching"
    # Marked as coming only when it is not in yet.
    agent_in "$cache/bin/$name" || (
      sleep 1 # its mark is written first
      agent_parts "$cache/bin/$name" || tell "native-sim: the agent could not be fetched ($cache/agent/npm.log)"
      rm -f "$cache/agent.fetching"
    ) >>"${log:-/dev/stderr}" 2>&1 &
    agent_in "$cache/bin/$name" || echo $! > "$cache/agent.fetching"
  else
    # Only a lamp-sim that reads a .env (it says so in voice-keys) is told to use one: an older bundle's is told `keys set relay`.
    if printf '%s\n' "$have" | grep -q '^\.env:'; then
      how="put $relay_var=... in .env here, run this again"
    else
      how="$sim keys set relay"
    fi
    tell "native-sim: no relay key: the lamp hears \"Hey Lamp\" and room sounds, not words ($how)"
  fi
fi
trap - EXIT
exec 2>&3 3>&- # lamp-sim keeps the terminal for its few lines
exec "$sim" run "$dir" ${log:+--log "$log"} ${kit:+"$kit"} ${page:+"$page"} ${agent:+"$agent"} ${voice:+"$voice"} "$@"
}

main "$@"
