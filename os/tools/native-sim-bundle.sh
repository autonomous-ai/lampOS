#!/usr/bin/env bash
# native-sim-bundle.sh BIN_DIR OS_ARCH OUT_DIR: packs the binaries and built-in skills of the native virtual lamp, and what
# native-sim.sh needs to fetch its agent (OpenClaw's lockfile, lamp-mcp's source; pai-tasks and pai-voice built with
# sim-paths and the forwarder example), into OUT_DIR/lamp-sim-OS_ARCH.tar.gz (and its .sha256), then runs the unpacked bundle with the
# developer kit and says its size and start time. Used by .github/workflows/lampos-sim-bundle.yml.
set -euo pipefail
bin=$1 name=lamp-sim-$2 out=$3
repo=$(cd "$(dirname "$0")/.." && pwd)
mkdir -p "$out"; out=$(cd "$out" && pwd)
work=$(mktemp -d)
sim=
dir=
trap '[ -z "$sim" ] || { kill "$sim" 2>/dev/null; wait "$sim" 2>/dev/null || true; }; rm -rf "$work" ${dir:+"$dir"}' EXIT

mkdir "$work/$name"
for part in pai-sim pai-body pai-control pai-bridge pai-skills pai-actions pai-phonon pai-ears pai-name pai-tasks \
  pai-schedule pai-expression pai-controls; do
  cp "$bin/$part" "$work/$name/"
  strip "$work/$name/$part"
done
cp "$bin/examples/forwarder" "$work/$name/lamp-forwarder"
strip "$work/$name/lamp-forwarder"
mkdir -p "$work/$name/agent/openclaw" "$work/$name/agent/sdk"
cp "$repo/crates/update/openclaw/package.json" "$repo/crates/update/openclaw/package-lock.json" "$work/$name/agent/openclaw/"
cp "$repo/tools/native-agent/requirements.lock" "$work/$name/agent/"
for sdk in python mcp; do
  mkdir "$work/$name/agent/sdk/$sdk"
  src="$repo/../sdk/$sdk"
  cp -R "$src/pyproject.toml" "$src/README.md" "$src/src" "$work/$name/agent/sdk/$sdk/"
done
cp "$repo/../sdk/mcp/LICENSE" "$work/$name/agent/sdk/mcp/"
cp "$repo/../sdk/python/setup.py" "$work/$name/agent/sdk/python/"
cp -R "$repo/../sdk/apps/mirror/dist" "$work/$name/agent/sdk/python/mirror-dist"
# The skills a lamp gets, as its update places them (no tests: the recorded inputs are 70 MB).
"$bin/lamp-update" product-skills --skills "$repo/../skills" --out "$work/$name/builtin-skills"
# Keep the product asset name stable. The release verifier checks the build inside.
git -C "$repo" rev-parse HEAD > "$work/$name/COMMIT"
find "$work/$name/agent/sdk" -type d -name __pycache__ -prune -exec rm -rf {} +
tar -C "$work" -czf "$out/$name.tar.gz" "$name"
(cd "$out" && { sha256sum "$name.tar.gz" 2>/dev/null || shasum -a 256 "$name.tar.gz"; } > "$name.tar.gz.sha256")
# The heavier parts, each its own download (native-sim.sh): the real voice, fetched when a key is set; memory and the policy, with --full.
pack() {
  local asset=lamp-sim-$1-$2 part
  shift 2
  mkdir "$work/$asset"
  for part in "$@"; do cp "$bin/$part" "$work/$asset/"; strip "$work/$asset/$part"; done
  tar -C "$work/$asset" -czf "$out/$asset.tar.gz" "$@"
  (cd "$out" && { sha256sum "$asset.tar.gz" 2>/dev/null || shasum -a 256 "$asset.tar.gz"; } > "$asset.tar.gz.sha256")
}
platform=${name#lamp-sim-}
pack voice "$platform" pai-voice pai-same-voice
pack full "$platform" pai-memory pai-policy

# The bundle as a developer gets it: unpacked elsewhere, nothing from the build beside it. (Silent: nobody listens here, and no voice model is fetched.)
mkdir "$work/run"; tar -C "$work/run" -xzf "$out/$name.tar.gz"
# The lamp's folder: short and under a private parent (Unix socket paths, pai-body's lock).
mkdir -p -m 700 "$HOME/.lampsim"; dir="$HOME/.lampsim/bundle-$$"
now() { python3 -c 'import time; print(time.monotonic())'; }
start=$(now)
PAI_SIM_SPEAKER=silent "$work/run/$name/pai-sim" run "$dir" --kit=8799 --listen 127.0.0.1:7799 2> "$work/sim.log" &
sim=$!
# Waits on the kit itself, not on a line of the log: pai-sim and its parts share that stderr, and a line can be torn mid-write.
door() { python3 -c 'import socket; socket.create_connection(("127.0.0.1", 8799), 1)' 2>/dev/null; }
for _ in $(seq 1 300); do door && break; kill -0 "$sim" 2>/dev/null || break; sleep 0.1; done
door || { cat "$work/sim.log"; echo "the kit's door did not open" >&2; exit 1; }
up=$(python3 -c "print(f'{$(now) - $start:.1f}')")
kit() { ROBOT=127.0.0.1:8799 PYTHONPATH="$repo/../sdk/python/src:$repo/../sdk/python/vendor" python3 -m pai "$@"; }
# The parts' own logs, for a hello that failed: pai-sim's copy of the body's last line is cut short.
parts() { for log in body expression; do echo "== $log.log"; tail -n 40 "$dir/$log.log" 2>/dev/null | cut -c1-200; done; echo "== body's exit report, its end"; grep -a '"port"' "$dir/body.log" | tail -n 1 | tail -c 1500; }
kit hello || { cat "$work/sim.log" "$dir/skills.log" 2>/dev/null; parts; echo "pai hello failed on the kit's door" >&2; exit 1; }
# A built-in skill runs; pai-skills may still be reading the folders just after "up".
served=
for _ in $(seq 1 50); do kit call skills/call '{"name":"dance","args":{"style":"calm"}}' > "$work/skill.log" 2>&1 && { served=yes; break; }; sleep 0.2; done
[ -n "$served" ] || { cat "$work/sim.log" "$work/skill.log" "$dir/skills.log"; echo "a built-in skill did not run" >&2; exit 1; }
# A skill of your own: pushed with the kit, then called.
mkdir "$work/my-nod"
printf 'needs = ["body"]\nkind = "installable"\nversion = "1.0.0"\ntool = "my_nod"\n\n[permissions]\nbody = true\n\n[[do]]\nbody = { gesture = "nod" }\n' > "$work/my-nod/skill.toml"
printf -- '---\nname: my-nod\ndescription: Nod once when asked.\n---\n\nNods once.\n' > "$work/my-nod/SKILL.md"
kit skill push "$work/my-nod" > "$work/skill.log" 2>&1 || { cat "$work/skill.log" "$dir/skills.log"; echo "pai skill push failed" >&2; exit 1; }
served=
for _ in $(seq 1 50); do kit call skills/call '{"name":"my_nod","args":{}}' > "$work/skill.log" 2>&1 && { served=yes; break; }; sleep 0.2; done
[ -n "$served" ] || { cat "$work/skill.log" "$dir/skills.log"; echo "the pushed skill did not run" >&2; exit 1; }
kill -0 "$sim" || { cat "$work/sim.log"; echo "the lamp ended" >&2; exit 1; }
# The schedule, the expression and the controls answer, and no part ended.
kit() { ROBOT=127.0.0.1:8799 PYTHONPATH="$repo/../sdk/python/src:$repo/../sdk/python/vendor" python3 -m pai "$@" 2>&1 || true; }
need() { grep -q "$1" <<< "$2" || { echo "$2"; cat "$work/sim.log"; echo "$3 did not answer" >&2; exit 1; }; }
need 'status: committed' "$(kit call actions/call '{"name":"set_timer","args":{"text":"tea","seconds":60}}')" pai-schedule
need 'enabled: true' "$(kit echo expression/state --once --seconds 10)" pai-expression
need 'enabled: true' "$(kit echo controls/state --once --seconds 10)" pai-controls
! grep 'ended; the lamp goes on without it' "$work/sim.log" || { cat "$work/sim.log"; exit 1; }

bytes() { wc -c < "$1" | tr -d ' '; }
total=0; while IFS= read -r part; do total=$((total + $(bytes "$part"))); done < <(find "$work/run/$name" -type f)
echo "$name: $((total / 1000000)) MB unpacked, $(($(bytes "$out/$name.tar.gz") / 1000000)) MB to download, up with the kit in $up s" | tee "$out/$name.txt"
