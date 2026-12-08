#!/usr/bin/env bash
# Kits' generated test media on the CDN, by sha256, so a TTS clip is made (and
# paid for) once and every builder fetches the same bytes. See
# lampOS/docs/evaluation/test-assets.md.
#
#   test-assets.sh push [--dry|--yes] <dir> <owner>
#   test-assets.sh fetch [--limit N] [--base URL] <manifest-url-or-file> <dest-dir>
#
# push: hashes the media under <dir> into a manifest ("<sha256>  <path under
# <dir>>"), uploads each file to lampos/test-assets/<owner>/<YYYYMMDD>/<path>
# without overwriting, then the manifest as .../manifest.sha256, and prints the
# manifest's CDN URL. It uploads only with --yes; without it (or with --dry)
# it prints the file list and uploads nothing.
# The CDN is public: only machine-made clips and synthetic images. Paths that
# look like a run's output, a recording or a camera frame are skipped; read the
# list before pushing with --yes all the same.
#
# fetch: for each manifest line, keeps <dest>/<path> if its sha256 matches,
# else downloads it from <base>/<path> (default base: the manifest's own
# directory) and checks the sha256; a mismatch fails. Never regenerates.
set -euo pipefail

BUCKET=gs://s3-autonomous-upgrade-3/lampos/test-assets
CDN=https://cdn.autonomous.ai/lampos/test-assets
MEDIA='\.(wav|mp3|m4a|aiff|flac|ogg|png|jpg|jpeg|webp)$'
# Never public: run outputs, recordings, mic and camera captures, journals.
PRIVATE='out-|/out/|-out/|rec|mic|capture|journal|dry-out|frames|faces|cam|sight|chrome|profile'

usage() { sed -n '6,7p' "$0" | sed 's/^# \{0,1\}//' >&2; exit 2; }

push() {
  local dry=0 yes=0
  case ${1:-} in --dry) dry=1; shift ;; --yes) yes=1; shift ;; esac
  [[ $# -eq 2 && -d $1 ]] || usage
  local dir=${1%/} owner=$2
  [[ $owner =~ ^[A-Za-z0-9._-]+$ ]] || { echo "owner: letters, digits, . _ - only" >&2; exit 2; }
  local dest
  dest=$owner/$(date +%Y%m%d)
  # Check the parent prefix: ls of an empty prefix fails, as test-assets/ did before its first push.
  if ((yes)) && ! gsutil -q ls "${BUCKET%/*}/" >/dev/null 2>&1; then
    echo "gsutil cannot reach $BUCKET: sign in first (gcloud auth login)" >&2; exit 1
  fi

  local manifest
  manifest=$(mktemp)
  trap "rm -f '$manifest'" EXIT
  (cd "$dir" && find . -type f | sed 's#^\./##' | { grep -Ei "$MEDIA" | grep -Eiv "$PRIVATE" || true; } | sort |
    while IFS= read -r f; do printf '%s  %s\n' "$(shasum -a 256 "$f" | cut -d' ' -f1)" "$f"; done) >"$manifest"
  [[ -s $manifest ]] || { echo "no media to push under $dir" >&2; exit 1; }

  if ((!yes)); then
    cut -c67- "$manifest" | sed "s#^#would upload $BUCKET/$dest/#"
    echo "would upload $BUCKET/$dest/manifest.sha256 ($(wc -l <"$manifest" | tr -d ' ') files)"
    ((dry)) && return
    echo "nothing uploaded: the CDN is public; read the list, then re-run with --yes" >&2; exit 1
  fi
  # gsutil cp -I drops the directories, so copy one directory at a time.
  cut -c67- "$manifest" | sed 's#[^/]*$##' | sort -u | while IFS= read -r sub; do
    cut -c67- "$manifest" | awk -v s="$sub" 'index($0, s) == 1 && !index(substr($0, length(s) + 1), "/")' |
      sed "s#^#$dir/#" | gsutil -m -q cp -n -I "$BUCKET/$dest/$sub"
  done
  gsutil -q cp -n "$manifest" "$BUCKET/$dest/manifest.sha256"
  echo "$CDN/$dest/manifest.sha256"
}

fetch() {
  local limit=0 base=
  while [[ ${1:-} == --* ]]; do
    case $1 in
      --limit) limit=$2; shift 2 ;;
      --base) base=${2%/}; shift 2 ;;
      *) usage ;;
    esac
  done
  [[ $# -eq 2 ]] || usage
  local src=$1 dest=${2%/} lines
  if [[ $src == http* ]]; then
    lines=$(curl -fsS "$src")
    base=${base:-${src%/*}}
  else
    lines=$(cat "$src")
    [[ -n $base ]] || { echo "a local manifest needs --base URL" >&2; exit 2; }
  fi
  ((limit > 0)) && lines=$(head -n "$limit" <<<"$lines")

  local sha path got kept=0 got_n=0
  # Check every line before writing anything: a 64-hex sha, then a relative
  # path with no ".." segment, so nothing lands outside <dest>.
  while IFS= read -r line; do
    [[ -n $line ]] || continue
    path=${line:66}
    if [[ ! $line =~ ^[0-9a-f]{64}\ \ . || $path == /* || /$path/ == */../* ]]; then
      echo "bad manifest line (refused, nothing fetched): $line" >&2; exit 1
    fi
  done <<<"$lines"

  while IFS= read -r line; do
    [[ -n $line ]] || continue
    sha=${line:0:64} path=${line:66}
    if [[ -f $dest/$path && $(shasum -a 256 "$dest/$path" | cut -d' ' -f1) == "$sha" ]]; then
      kept=$((kept + 1)); continue
    fi
    mkdir -p "$(dirname "$dest/$path")"
    # ponytail: only spaces are escaped in the URL; add others if a path needs them.
    curl -fsS -o "$dest/$path" "$base/${path// /%20}"
    got=$(shasum -a 256 "$dest/$path" | cut -d' ' -f1)
    [[ $got == "$sha" ]] || { echo "sha256 mismatch: $path (want $sha, got $got)" >&2; rm -f "$dest/$path"; exit 1; }
    got_n=$((got_n + 1))
  done <<<"$lines"
  echo "kept $kept, fetched $got_n, into $dest"
}

[[ $# -ge 1 ]] || usage
cmd=$1; shift
case $cmd in
  push) push "$@" ;;
  fetch) fetch "$@" ;;
  *) usage ;;
esac
