#!/usr/bin/env bash
# Which bundle native-sim.sh runs when it fetches one, against a stand-in `gh`: only a push (or
# schedule) run of this repository's lamp-voice, at a commit on it, with a matching checksum.
set -euo pipefail
tools=$(cd "$(dirname "$0")" && pwd)
case "$(uname -s)-$(uname -m)" in
  Linux-x86_64) platform=linux-x64 ;;
  Darwin-arm64) platform=macos-arm64 ;;
  *) echo "native-sim-test: skipped on $(uname -s) $(uname -m)"; exit 0 ;;
esac
name=lamp-sim-$platform
work=$(mktemp -d); trap 'rm -rf "$work"' EXIT
mkdir -p "$work/bin" "$work/made/$name"
printf '#!/bin/sh\necho "ran the bundle of run $(cat "$(dirname "$0")/run")"\n' > "$work/made/$name/lamp-sim"
chmod +x "$work/made/$name/lamp-sim"
cat > "$work/bin/gh" <<'GH'
#!/usr/bin/env bash
# $FAKE: runs.tsv (id sha event branch repository), on-branch (shas on lamp-voice), sum (good|bad|none).
case "$1 $2" in
  "api repos/"*)
    case $2 in
      */runs\?*) event=${2#*&event=}; event=${event%%&*}
        # As GitHub would, but a pull request's run is let through the push filter too: the script
        # itself must refuse it.
        awk -F'\t' -v e="$event" '$3 == e || (e == "push" && $3 == "pull_request")' "$FAKE/runs.tsv" ;;
      */compare/*) sha=${2##*...}; if grep -qx "$sha" "$FAKE/on-branch"; then echo behind; else echo diverged; fi ;;
    esac ;;
  "run list") awk -F'\t' '$4 == "lamp-voice" { print $1; exit }' "$FAKE/runs.tsv" ;; # by branch name alone
  "run download")
    run=$3; while [ "$1" != -n ]; do shift; done; name=$2; to=$4
    echo "$run" > "$FAKE/../made/$name/run"
    tar -C "$FAKE/../made" -czf "$to/$name.tar.gz" "$name"
    case $(cat "$FAKE/sum") in
      good) (cd "$to" && { sha256sum "$name.tar.gz" 2>/dev/null || shasum -a 256 "$name.tar.gz"; } > "$name.tar.gz.sha256") ;;
      bad) echo "0000  $name.tar.gz" > "$to/$name.tar.gz.sha256" ;;
    esac ;;
esac
GH
chmod +x "$work/bin/gh"
fetch() { # fetch SUM: runs the script with a fresh cache; its output and exit status
  rm -rf "$work/home"; mkdir -p "$work/home" "$work/fake"
  printf '%s' "$1" > "$work/fake/sum"
  HOME="$work/home" XDG_CACHE_HOME="$work/home/cache" FAKE="$work/fake" PATH="$work/bin:$PATH" \
    bash "$tools/native-sim.sh" 2>&1
}
fail() { echo "native-sim-test: $1: $2" >&2; exit 1; }
row() { printf '%s\t%s\t%s\t%s\t%s\n' "$@"; }

mkdir -p "$work/fake"
printf 'good\nfork\npr\nolder\n' > "$work/fake/on-branch"
{
  row 900 fork pull_request lamp-voice someone/lampOS   # a fork's branch named lamp-voice
  row 800 fork push lamp-voice someone/lampOS           # not this repository
  row 700 pr pull_request lamp-voice autonomous-ai/lampOS
  row 600 gone push lamp-voice autonomous-ai/lampOS     # its commit is not on lamp-voice
  row 500 good push lamp-voice autonomous-ai/lampOS
  row 400 older push lamp-voice autonomous-ai/lampOS
} > "$work/fake/runs.tsv"
said=$(fetch good) || fail "the good run" "$said"
[ "$said" = "ran the bundle of run 500" ] || fail "which run" "$said"
said=$(fetch bad) && fail "a wrong checksum was taken" "$said"
case $said in *"does not match"*) ;; *) fail "wrong checksum" "$said" ;; esac
said=$(fetch none) && fail "a missing checksum was taken" "$said"
case $said in *"no checksum"*) ;; *) fail "missing checksum" "$said" ;; esac
grep -v -e '^500' -e '^400' "$work/fake/runs.tsv" > "$work/fake/runs.left"
mv "$work/fake/runs.left" "$work/fake/runs.tsv"
said=$(fetch good) && fail "an untrusted run was taken" "$said"
case $said in *"no bundle yet"*) ;; *) fail "nothing trusted" "$said" ;; esac
echo "native-sim-test: ok"
