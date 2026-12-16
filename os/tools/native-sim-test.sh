#!/usr/bin/env bash
# Which bundle native-sim.sh runs when it fetches one, against a stand-in `curl`: the one on the
# highest kit version's release that carries it, with a matching checksum.
set -euo pipefail
tools=$(cd "$(dirname "$0")" && pwd)
case "$(uname -s)-$(uname -m)" in
  Linux-x86_64) platform=linux-x64 ;;
  Darwin-arm64) platform=macos-arm64 ;;
  *) echo "native-sim-test: skipped on $(uname -s) $(uname -m)"; exit 0 ;;
esac
name=lamp-sim-$platform
work=$(mktemp -d); trap 'rm -rf "$work"' EXIT
mkdir -p "$work/bin" "$work/made/$name" "$work/fake"
# The folders above the test's HOME are /tmp's: stat says they are private, unless a test says otherwise ($work/fake/mode).
printf '700 %s\n' "$(id -u)" > "$work/fake/mode"
printf '#!/bin/sh\ncat "%s"\n' "$work/fake/mode" > "$work/bin/stat"; chmod +x "$work/bin/stat"
printf '#!/bin/sh\necho "given $*"\necho "ran the bundle of $(cat "$(dirname "$0")/from")"\n' > "$work/made/$name/lamp-sim"
chmod +x "$work/made/$name/lamp-sim"
cat > "$work/bin/curl" <<'CURL'
#!/usr/bin/env bash
# $FAKE: tags (kit versions, as git lists them), released (versions whose release has the bundle),
# sum (good|bad|down).
to=; url=; code=
while [ $# -gt 0 ]; do case $1 in -o) to=$2; shift ;; -w) code=yes; shift ;; -*) ;; *) url=$1 ;; esac; shift; done
tag=${url#*/releases/download/}; tag=${tag%%/*}; version=${tag#physical-ai-sdk-}; file=${url##*/}
case $url in
  */git/matching-refs/*)
    [ ! -f "$FAKE/rate-limited" ] || exit 22
    while read -r v; do printf '  { "ref": "refs/tags/physical-ai-sdk-%s", "url": "x" },\n' "$v"; done < "$FAKE/tags" ;;
  *.tar.gz.sha256)
    [ "$(cat "$FAKE/sum")" != down ] || { printf 504; exit 0; }
    grep -qx "$version" "$FAKE/released" || { printf 404; exit 0; }
    name=${file%.tar.gz.sha256}
    mkdir -p "$FAKE/../made/$name" # a part beside the bundle (voice, full) is made as it is asked for
    echo "$tag" > "$FAKE/../made/$name/from"
    tar -C "$FAKE/../made" -czf "$FAKE/$name.tar.gz" "$name"
    if [ "$(cat "$FAKE/sum")" = good ]; then
      { sha256sum "$FAKE/$name.tar.gz" 2>/dev/null || shasum -a 256 "$FAKE/$name.tar.gz"; } > "$to"
    else
      echo "0000  $name.tar.gz" > "$to"
    fi
    [ -z "$code" ] || printf 200 ;;
  *.tar.gz)
    # $FAKE/drops: how many tries of this download die half way, as a reset stream does.
    left=$(cat "$FAKE/drops" 2>/dev/null || echo 0)
    [ "$left" -le 0 ] || { echo $((left - 1)) > "$FAKE/drops"; head -c 10 "$FAKE/$file" > "$to"; exit 92; }
    cp "$FAKE/$file" "$to" ;;
esac
CURL
chmod +x "$work/bin/curl"
printf '#!/bin/sh\n' > "$work/bin/sleep"; chmod +x "$work/bin/sleep" # the waits between tries
printf '#!/bin/sh\nexit 1\n' > "$work/bin/uv"; chmod +x "$work/bin/uv" # no Python is set up here
fetch() { # fetch SUM [OPTION...]: runs the script as `curl | bash` does, with a fresh cache
  rm -rf "$work/home"; mkdir -p "$work/home"
  printf '%s' "$1" > "$work/fake/sum"
  HOME="$work/home" XDG_CACHE_HOME="$work/home/cache" FAKE="$work/fake" PATH="$work/bin:$PATH" \
    bash -s -- "${@:2}" < "$tools/native-sim.sh" 2>&1
}
fail() { echo "native-sim-test: $1: $2" >&2; exit 1; }

# As git lists tags, by letters (0.1.10 before 0.1.9); the highest, 0.1.11, has no bundle.
printf '0.1.10\n0.1.11\n0.1.8\n0.1.9\n' > "$work/fake/tags"
printf '0.1.8\n0.1.9\n0.1.10\n' > "$work/fake/released"
ran() { printf '%s\n' "$1" | tail -1; }
said=$(fetch good) || fail "the highest release with a bundle" "$said"
[ "$(ran "$said")" = "ran the bundle of physical-ai-sdk-0.1.10" ] || fail "which release" "$said"
# The browser page is on unless turned off; --no-page is the script's own and lamp-sim is not given it.
given() { printf '%s\n' "$1" | sed -n 's/^given run [^ ]* --log [^ ]* //p'; }
[ "$(given "$said")" = "--kit --page" ] || fail "the page by default" "$said"
said=$(fetch good --no-page --listen "127.0.0.1:1 x") || fail "--no-page" "$said"
[ "$(given "$said")" = "--kit --listen 127.0.0.1:1 x" ] || fail "--no-page" "$said"
# A download that dies is tried again, five times in all, and never run half.
echo 4 > "$work/fake/drops"
said=$(fetch good) || fail "a download that died four times" "$said"
[ "$(ran "$said")" = "ran the bundle of physical-ai-sdk-0.1.10" ] || fail "which release after retries" "$said"
echo 5 > "$work/fake/drops"
said=$(fetch good) && fail "a download that never finished was run" "$said"
case $said in *"could not download"*) ;; *) fail "download never finished" "$said" ;; esac
rm "$work/fake/drops"
said=$(fetch bad) && fail "a wrong checksum was taken" "$said"
case $said in *"does not match"*) ;; *) fail "wrong checksum" "$said" ;; esac
# The terminal's few lines: the rest is in the lamp's log.
logged() { cat "$work/home/.lampsim/native/sim.log"; }
# A bundle with the forwarder runs with --agent: no relay key, nothing fetched; with one, the agent's
# parts are fetched first, and a fetch that fails (here: no Node to download) still starts the lamp.
cp "$work/made/$name/lamp-sim" "$work/lamp-sim.plain"
cat > "$work/made/$name/lamp-sim" <<'SIM'
#!/bin/sh
[ "$1" != voice-keys ] || { [ -z "${FAKE_DOTENV:-}" ] || echo ".env: read from the folder you start in, then ~/.lampos/.env"; echo "relay.key: ${FAKE_RELAY:-not set}"; exit 0; }
shift 4
echo "ran with $*"
SIM
printf '#!/bin/sh\n' > "$work/made/$name/lamp-forwarder"; chmod +x "$work/made/$name/lamp-forwarder"
mkdir -p "$work/made/$name/agent/openclaw"; echo '{}' > "$work/made/$name/agent/openclaw/package-lock.json"
said=$(fetch good) || fail "an agent bundle with no key" "$said"
[ "$(ran "$said")" = "ran with --kit --page --agent" ] || fail "--agent" "$said"
case $said in *"fetching the agent"*) fail "fetched with no key" "$said" ;; esac
case $said in *"no relay key"*"not words"*) ;; *) fail "no key is not said" "$said" ;; esac
# The hint follows the lamp-sim that runs: one that reads a .env (it says so in voice-keys) is told to use one, an older one `keys set relay`.
case $said in *"keys set relay)"*) ;; *) fail "an older lamp-sim is told keys set relay" "$said" ;; esac
case $said in *".env"*) fail "an older lamp-sim is told a .env" "$said" ;; esac
said=$(FAKE_DOTENV=1 fetch good) || fail "a lamp-sim that reads a .env" "$said"
case $said in *"put LAMP_RELAY_KEY=... in .env here"*) ;; *) fail "a lamp-sim that reads a .env is told one" "$said" ;; esac
case $said in *"keys set"*) fail "a lamp-sim that reads a .env is told keys set" "$said" ;; esac
said=$(FAKE_RELAY="set (file)" fetch good) || fail "a failed agent fetch stopped the lamp" "$said"
# With a key: the voice's own download, the real voice asked for, and the agent fetched beside the lamp, never before it.
case $said in *"ran with --kit --page --agent --real-voice=second"*) ;; *) fail "the real voice with a key" "$said" ;; esac
case $said in *"could not be fetched"*) ;; *) fail "a failed agent fetch is not said" "$said" ;; esac
case $(logged) in *"fetching the agent, once"*) ;; *) fail "the agent's fetch is not logged" "$(logged)" ;; esac
case $said in *"fetching the agent"*|*"downloading"*) fail "the terminal is noisy" "$said" ;; esac
said=$(fetch good --verbose) || fail "--verbose" "$said"
case $said in *"downloading the virtual lamp"*) ;; *) fail "--verbose says everything" "$said" ;; esac
said=$(FAKE_RELAY="set (file)" fetch good --page=9) || fail "--page=PORT" "$said"
case $said in *"ran with "*"--real-voice=second"*) ;; *) fail "--page=PORT keeps the voice" "$said" ;; esac
# --full also takes memory and the policy.
said=$(fetch good --full 2>&1) || fail "--full" "$said"
case $said in *"ran with --kit --page --agent --full"*) ;; *) fail "--full" "$said" ;; esac
# The agent's python packages: with OpenClaw already in (so only the python step is left), a stand-in python3 records what pip is asked.
# A bundle with agent/requirements.lock installs from it with --require-hashes and stamps the venv with its sum; a bundle without one is
# said to predate it and installs unpinned; a venv of another lock is made again.
cat > "$work/bin/python3" <<'PY'
#!/bin/sh
# python3 -m venv DIR: a venv whose pip records its arguments and "installs" lamp-mcp. `-c` is the version question.
[ "$1" != -c ] || exit 0
dir=$3; mkdir -p "$dir/bin"
printf '#!/bin/sh\necho "$*" >> "$(dirname "$0")/../pip.args"\ntouch "$(dirname "$0")/lamp-mcp"; chmod +x "$(dirname "$0")/lamp-mcp"\n' > "$dir/bin/pip"
chmod +x "$dir/bin/pip"
PY
chmod +x "$work/bin/python3"
c="$work/home/cache/lampos-sim/agent"
wait_for() { for _ in $(seq 1 100); do eval "$1" && return 0; /bin/sleep 0.1; done; return 1; } # the agent's parts are made beside the lamp
python_step() { # python_step [LOCK-TEXT]: a fresh cache with OpenClaw in, the bundle with that lock (none when empty), the lamp started with a key
  rm -rf "$work/home"; mkdir -p "$work/home" "$work/made/$name/agent/openclaw"
  printf '%s' good > "$work/fake/sum"
  mkdir -p "$c/node_modules/.bin"; : > "$c/node_modules/.bin/openclaw"; chmod +x "$c/node_modules/.bin/openclaw"
  printf '%s' "24.22.2-$({ sha256sum "$work/made/$name/agent/openclaw/package-lock.json" 2>/dev/null || shasum -a 256 "$work/made/$name/agent/openclaw/package-lock.json"; } | cut -d' ' -f1)" > "$c/stamp"
  rm -f "$work/made/$name/agent/requirements.lock"
  [ -z "${1:-}" ] || printf '%s' "$1" > "$work/made/$name/agent/requirements.lock"
  HOME="$work/home" XDG_CACHE_HOME="$work/home/cache" FAKE="$work/fake" FAKE_RELAY="set (file)" PATH="$work/bin:$PATH" \
    bash -s < "$tools/native-sim.sh" 2>&1
  wait_for '[ -f "$c/venv/lock.sha" ]' || true
}
printf '#!/bin/sh\n' > "$work/made/$name/lamp-forwarder"; chmod +x "$work/made/$name/lamp-forwarder"
cat > "$work/made/$name/lamp-sim" <<'SIM'
#!/bin/sh
[ "$1" != voice-keys ] || { echo "relay.key: ${FAKE_RELAY:-not set}"; exit 0; }
shift 4
echo "ran with $*"
SIM
said=$(python_step "pinned set 1") || fail "a bundle with the lock" "$said"
case $said in *"predates"*) fail "a bundle with the lock is said to predate it" "$said" ;; esac
case $(cat "$c/venv/pip.args") in *"--require-hashes -r "*"/agent/requirements.lock"*"--no-deps --no-build-isolation"*) ;; *) fail "the pinned install" "$(cat "$c/venv/pip.args")" ;; esac
[ "$(cat "$c/venv/lock.sha")" = "$({ sha256sum "$work/made/$name/agent/requirements.lock" 2>/dev/null || shasum -a 256 "$work/made/$name/agent/requirements.lock"; } | cut -d' ' -f1)" ] || fail "the venv's stamp" "$(cat "$c/venv/lock.sha")"
said=$(python_step "") || fail "a bundle with no lock" "$said"
case $(logged) in *"predates the pinned agent packages"*) ;; *) fail "a bundle with no lock is not said" "$(logged)" ;; esac
case $(cat "$c/venv/pip.args") in *"--require-hashes"*) fail "no lock, yet hashes asked" "$(cat "$c/venv/pip.args")" ;; esac
[ "$(cat "$c/venv/lock.sha")" = unpinned ] || fail "the unpinned stamp" "$(cat "$c/venv/lock.sha")"
# A venv made for another lock is made again (a lock bump reaches an existing install).
printf 'old' > "$c/venv/lock.sha"; : > "$c/venv/pip.args"
printf '%s' "pinned set 2" > "$work/made/$name/agent/requirements.lock"
HOME="$work/home" XDG_CACHE_HOME="$work/home/cache" FAKE="$work/fake" FAKE_RELAY="set (file)" PATH="$work/bin:$PATH" bash -s < "$tools/native-sim.sh" >/dev/null 2>&1 || true
new=$({ sha256sum "$work/made/$name/agent/requirements.lock" 2>/dev/null || shasum -a 256 "$work/made/$name/agent/requirements.lock"; } | cut -d' ' -f1)
wait_for '[ "$(cat "$c/venv/lock.sha" 2>/dev/null)" = "$new" ]' || fail "the venv of another lock was not made again" "$(cat "$c/venv/lock.sha" 2>&1)"
case $(cat "$c/venv/pip.args") in *"--require-hashes"*) ;; *) fail "a venv of another lock was kept" "$(cat "$c/venv/pip.args" 2>&1)" ;; esac
# A python3 older than 3.10 (a Mac's own is 3.9) is passed over: the next one that is new enough makes the venv, else uv's.
cp "$work/bin/python3" "$work/bin/newer-python"
printf '#!/bin/sh\n[ "$1" = -c ] || echo "the old python made a venv" >&2\nexit 1\n' > "$work/bin/python3"
said=$(NATIVE_SIM_PYTHONS="python3 newer-python" python_step "pinned set 3") || fail "a newer python beside an old one" "$said"
[ -f "$c/venv/lock.sha" ] || fail "the newer python was not used" "$(cat "$c/pip.log" 2>&1)"
printf '#!/bin/sh\necho "$*" > "%s/uv.args"\nfor dir; do :; done\n"%s/bin/newer-python" -m venv "$dir"\n' "$work" "$work" > "$work/bin/uv"
chmod +x "$work/bin/uv"
said=$(NATIVE_SIM_PYTHONS=python3 python_step "pinned set 4") || fail "no python new enough" "$said"
[ -f "$c/venv/lock.sha" ] || fail "uv's Python was not used" "$(cat "$c/pip.log" 2>&1)"
case $(cat "$work/uv.args") in "venv --quiet --seed --python 3.12 "*) ;; *) fail "what uv was asked" "$(cat "$work/uv.args")" ;; esac
rm -f "$work/bin/python3" "$work/bin/newer-python" "$work/bin/uv"
mv "$work/lamp-sim.plain" "$work/made/$name/lamp-sim"
rm -r "$work/made/$name/lamp-forwarder" "$work/made/$name/agent"
# GitHub failing is said, never read as "no bundle here" and an older one run.
said=$(fetch down) && fail "a failed read was passed over" "$said"
case $said in *"could not read"*504*) ;; *) fail "GitHub down" "$said" ;; esac
: > "$work/fake/released"
said=$(fetch good) && fail "a bundle that is on no release was run" "$said"
case $said in *"no kit release has a bundle"*) ;; *) fail "nothing released" "$said" ;; esac
# Before the first public SDK bundle, use the known simulator, including with no SDK tags.
echo lampos-kit-0.1.106 > "$work/fake/released"
for tags in 0.1.113rc3 0.1.113 ""; do
  printf '%s' "$tags" > "$work/fake/tags"
  [ -z "$tags" ] || echo >> "$work/fake/tags"
  said=$(fetch good) || fail "pre-rename bundle" "$said"
  [ "$(ran "$said")" = "ran the bundle of lampos-kit-0.1.106" ] || fail "fallback tag" "$said"
  case $said in *"replace LAMP with ROBOT"*) ;; *) fail "missing ROBOT hint" "$said" ;; esac
done
said=$(fetch bad) && fail "bad fallback checksum accepted" "$said"
case $said in *"does not match"*) ;; *) fail "bad fallback checksum" "$said" ;; esac
# The printed command needs no tags API, even when a newer SDK bundle exists.
printf '0.1.113\n0.1.113rc3\n' > "$work/fake/tags"
printf 'lampos-kit-0.1.106\n0.1.113\n' > "$work/fake/released"
touch "$work/fake/rate-limited"
said=$(fetch good --from=lampos-kit-0.1.106) || fail "explicit tag needs no API" "$said"
[ "$(ran "$said")" = "ran the bundle of lampos-kit-0.1.106" ] || fail "pinned tag" "$said"
said=$(fetch bad --from=lampos-kit-0.1.106) && fail "bad pinned checksum accepted" "$said"
case $said in *"does not match"*) ;; *) fail "bad pinned checksum" "$said" ;; esac
rm "$work/fake/rate-limited"
said=$(fetch good) || fail "final SDK available" "$said"
[ "$(ran "$said")" = "ran the bundle of physical-ai-sdk-0.1.113" ] || fail "final SDK tag" "$said"
# A minimal Linux install needs the audio runtime even for a silent skill.
mkdir "$work/linux"
printf '#!/bin/sh\ncase $1 in -s) echo Linux ;; -m) echo x86_64 ;; esac\n' > "$work/linux/uname"
printf '#!/bin/sh\necho "libasound.so.2 => not found"\n' > "$work/linux/ldd"
mkdir -p "$work/made/lamp-sim-linux-x64"
touch "$work/made/lamp-sim-linux-x64/lamp-ears"
chmod +x "$work/linux/"* "$work/made/lamp-sim-linux-x64/lamp-ears"
said=$(PATH="$work/linux:$PATH" fetch good) && fail "missing ALSA" "$said"
case $said in *"missing libasound.so.2"*"libasound2"*) ;; *) fail "ALSA hint" "$said" ;; esac
rm "$work/made/lamp-sim-linux-x64/lamp-ears"
# Folders others can write are said before anything is downloaded, with a fix to paste.
if [ "$(uname -s)" = Linux ]; then
  printf '0.1.10\n' > "$work/fake/tags"; printf '0.1.10\n' > "$work/fake/released"
  printf '775 %s\n' "$(id -u)" > "$work/fake/mode"
  said=$(fetch good) && fail "a lamp was started under a folder others can write" "$said"
  case $said in *"Fix it with: chmod go-w "*) ;; *) fail "the folder's fix" "$said" ;; esac
  case $said in *"ran the bundle"*) fail "it downloaded first" "$said" ;; esac
  printf '700 %s\n' "$(id -u)" > "$work/fake/mode"
fi
# A computer with no bundle is told in one line what to run instead (the one-liner is all it has).
mkdir "$work/other"
printf '#!/bin/sh\ncase $1 in -s) echo Darwin ;; -m) echo x86_64 ;; esac\n' > "$work/other/uname"
chmod +x "$work/other/uname"
said=$(PATH="$work/other:$PATH" fetch good) && fail "a computer with no bundle ran one" "$said"
[ "$said" = "native-sim: no bundle for Darwin x86_64; Physical Skills need Apple silicon or x86-64 Linux. Use pai sim for SDK lessons only." ] || fail "no bundle for this computer" "$said"
# `--mujoco` with no world to be had says so and starts the lamp without it; a bare `--mujoco` never reaches lamp-sim.
printf '0.1.10\n' > "$work/fake/tags"; printf '0.1.10\n' > "$work/fake/released"
printf '#!/bin/sh\necho "options: $*"\n' > "$work/made/$name/lamp-sim"
rm -rf "$work/home"; mkdir -p "$work/home"; printf good > "$work/fake/sum"
said=$(HOME="$work/home" XDG_CACHE_HOME="$work/home/cache" FAKE="$work/fake" PATH="$work/bin:$PATH" \
  bash -s -- --mujoco < "$tools/native-sim.sh" 2>&1) || fail "--mujoco with no world ended the start" "$said"
case $said in *"--mujoco is OFF"*) ;; *) fail "--mujoco off not said" "$said" ;; esac
case $(ran "$said") in *--mujoco*) fail "a bare --mujoco reached lamp-sim" "$said" ;; esac
# Signed-out rehearsal: drafts return 404, RCs sort numerically, then the final wins.
mv "$work/made/$name/lamp-sim" "$work/made/$name/pai-sim"
printf '#!/bin/sh\necho "new $(cat "$(dirname "$0")/from")"\n' > "$work/made/$name/pai-sim"
printf '0.1.113rc9\n0.1.113rc10\n0.1.113\n0.1.114rc1\n' > "$work/fake/tags"
printf '0.1.113rc9\n0.1.113rc10\n' > "$work/fake/released"
said=$(fetch good) || fail "public candidate" "$said"
[ "$(ran "$said")" = "new physical-ai-sdk-0.1.113rc10" ] || fail "candidate order" "$said"
echo 0.1.113 >> "$work/fake/released"
said=$(fetch good) || fail "public final" "$said"
[ "$(ran "$said")" = "new physical-ai-sdk-0.1.113" ] || fail "final order" "$said"
said=$(fetch good --from=physical-ai-sdk-0.1.113rc9) || fail "explicit candidate" "$said"
[ "$(ran "$said")" = "new physical-ai-sdk-0.1.113rc9" ] || fail "explicit tag" "$said"
echo "native-sim-test: ok"
