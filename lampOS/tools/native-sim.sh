#!/usr/bin/env bash
# The virtual lamp on this computer with no Docker and no build:
#
#     lampOS/tools/native-sim.sh [BUNDLE.tar.gz] [lamp-sim run options...]
#
# With no bundle named, it fetches the newest one CI built for this computer (Linux x86_64 or
# macOS arm64) with `gh run download` (you are signed in: gh auth login). Nothing is published as a
# release yet. The kit's door is on 127.0.0.1:8765: `export LAMP=127.0.0.1:8765`, then `lm hello`.
set -euo pipefail
repo=autonomous-ai/lampOS
workflow=lampos-sim-bundle.yml
case "$(uname -s)-$(uname -m)" in
  Linux-x86_64) platform=linux-x64 ;;
  Darwin-arm64) platform=macos-arm64 ;;
  *) echo "native-sim: no bundle for $(uname -s) $(uname -m); use tools/virtual-lamp-docker.sh or lm sim" >&2; exit 2 ;;
esac
name=lamp-sim-$platform
cache=${XDG_CACHE_HOME:-$HOME/.cache}/lampos-sim

# The newest run whose bundle may be run here: a push (or schedule) of this repository's own
# lamp-voice, at a commit that is on lamp-voice. A pull request's run never counts, whatever its
# branch is called: a fork can name its branch lamp-voice.
trusted_run() {
  local event id sha ran branch from state
  for event in push schedule; do
    gh api "repos/$repo/actions/workflows/$workflow/runs?branch=lamp-voice&event=$event&status=success&per_page=10" \
      -q '.workflow_runs[] | [.id, .head_sha, .event, .head_branch, .head_repository.full_name] | @tsv'
  done | sort -t "$(printf '\t')" -k1,1nr | while IFS="$(printf '\t')" read -r id sha ran branch from; do
    case $ran in push | schedule) ;; *) continue ;; esac
    [ "$branch" = lamp-voice ] && [ "$from" = "$repo" ] || continue
    state=$(gh api "repos/$repo/compare/lamp-voice...$sha" -q .status) || continue
    case $state in identical | behind) echo "$id"; break ;; esac
  done
}

if [ "${1:-}" != "" ] && [ "${1#--}" = "$1" ]; then
  bundle=$1; shift
  need_sum=
else
  command -v gh >/dev/null || { echo "native-sim: gh is needed to fetch the bundle (or name a $name.tar.gz)" >&2; exit 2; }
  run=$(trusted_run)
  [ -n "$run" ] || { echo "native-sim: lamp-voice has no bundle yet" >&2; exit 1; }
  if [ ! -f "$cache/$run/$name.tar.gz" ]; then
    mkdir -p "$cache/$run"
    gh run download "$run" -R "$repo" -n "$name" -D "$cache/$run"
  fi
  bundle=$cache/$run/$name.tar.gz
  need_sum=yes
fi
[ -f "$bundle" ] || { echo "native-sim: $bundle: no such file" >&2; exit 2; }
if [ -f "$bundle.sha256" ]; then
  want=$(cut -d' ' -f1 < "$bundle.sha256")
  got=$({ sha256sum "$bundle" 2>/dev/null || shasum -a 256 "$bundle"; } | cut -d' ' -f1)
  [ "$want" = "$got" ] || { echo "native-sim: $bundle does not match its .sha256" >&2; exit 1; }
elif [ -n "$need_sum" ]; then
  echo "native-sim: the run kept no checksum for $name.tar.gz" >&2; exit 1
fi
mkdir -p "$cache/bin"
rm -rf "${cache:?}/bin/$name"
tar -C "$cache/bin" -xzf "$bundle"
mkdir -p -m 700 "$HOME/.lampsim"
kit=--kit
for option in "$@"; do case $option in --kit | --kit=*) kit= ;; esac; done
exec "$cache/bin/$name/lamp-sim" run "$HOME/.lampsim/native" ${kit:+"$kit"} "$@"
