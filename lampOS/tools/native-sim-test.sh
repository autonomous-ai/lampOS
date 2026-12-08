#!/usr/bin/env bash
# Which bundle native-sim.sh runs when it fetches one, against a stand-in `curl`: the one on the
# highest kit release that carries it, never another release's, with a matching checksum.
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
printf '#!/bin/sh\necho "ran the bundle of $(cat "$(dirname "$0")/from")"\n' > "$work/made/$name/lamp-sim"
chmod +x "$work/made/$name/lamp-sim"
cat > "$work/bin/curl" <<'CURL'
#!/usr/bin/env bash
# $FAKE: page1, page2 (the API's pages: one asset a line, "tag/file"), sum (good|bad|none).
to=; url=
while [ $# -gt 0 ]; do case $1 in -o) to=$2; shift ;; -*) ;; *) url=$1 ;; esac; shift; done
case $url in
  https://api.github.com/*)
    page=$FAKE/page${url##*&page=}
    [ -f "$page" ] || { echo '[]'; exit 0; }
    while read -r asset; do
      printf '{"tag_name":"%s","browser_download_url":"https://github.com/autonomous-ai/lampOS/releases/download/%s"}\n' "${asset%/*}" "$asset"
    done < "$page" ;;
  *.tar.gz.sha256)
    [ "$(cat "$FAKE/sum")" != none ] || exit 22
    tag=${url%/*}; tag=${tag##*/}; name=${url##*/}; name=${name%.tar.gz.sha256}
    echo "$tag" > "$FAKE/../made/$name/from"
    tar -C "$FAKE/../made" -czf "$FAKE/$name.tar.gz" "$name"
    if [ "$(cat "$FAKE/sum")" = good ]; then
      { sha256sum "$FAKE/$name.tar.gz" 2>/dev/null || shasum -a 256 "$FAKE/$name.tar.gz"; } > "$to"
    else
      echo "0000  $name.tar.gz" > "$to"
    fi ;;
  *.tar.gz) cp "$FAKE/${url##*/}" "$to" ;;
esac
CURL
chmod +x "$work/bin/curl"
fetch() { # fetch SUM: runs the script as `curl | bash` does, with a fresh cache
  rm -rf "$work/home"; mkdir -p "$work/home"
  printf '%s' "$1" > "$work/fake/sum"
  HOME="$work/home" XDG_CACHE_HOME="$work/home/cache" FAKE="$work/fake" PATH="$work/bin:$PATH" \
    bash < "$tools/native-sim.sh" 2>&1
}
fail() { echo "native-sim-test: $1: $2" >&2; exit 1; }

# The first page has only other releases; versions compare as numbers (0.1.10 after 0.1.9).
printf 'lampos-lamp-voice-18572/%s.tar.gz\nlampos-kit-0.1.58/lampos_kit-0.1.58-py3-none-any.whl\n' "$name" > "$work/fake/page1"
printf 'lampos-kit-0.1.9/%s.tar.gz\nlampos-kit-0.1.10/%s.tar.gz\nlampos-kit-0.1.10/%s.tar.gz.sha256\n' "$name" "$name" "$name" > "$work/fake/page2"
said=$(fetch good) || fail "the newest kit release" "$said"
[ "$(printf '%s\n' "$said" | tail -1)" = "ran the bundle of lampos-kit-0.1.10" ] || fail "which release" "$said"
said=$(fetch bad) && fail "a wrong checksum was taken" "$said"
case $said in *"does not match"*) ;; *) fail "wrong checksum" "$said" ;; esac
said=$(fetch none) && fail "a missing checksum was taken" "$said"
case $said in *"no checksum"*) ;; *) fail "missing checksum" "$said" ;; esac
rm "$work/fake/page2"
said=$(fetch good) && fail "another release's bundle was taken" "$said"
case $said in *"no kit release has a bundle"*) ;; *) fail "nothing on a kit release" "$said" ;; esac
echo "native-sim-test: ok"
