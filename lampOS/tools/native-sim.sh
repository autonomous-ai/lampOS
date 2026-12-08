#!/usr/bin/env bash
# The virtual lamp on this computer with no Docker and no build:
#
#     curl -fsSL https://raw.githubusercontent.com/autonomous-ai/lampOS/lamp-voice/lampOS/tools/native-sim.sh | bash
#     lampOS/tools/native-sim.sh [BUNDLE.tar.gz] [lamp-sim run options...]
#
# With no bundle named, it fetches the one on the newest kit release that has this computer's
# (Linux x86_64 or macOS arm64) and checks it against the release's .sha256. The kit's door is on
# 127.0.0.1:8765: `export LAMP=127.0.0.1:8765`, then `lm hello`.
set -euo pipefail
repo=autonomous-ai/lampOS

# The highest kit version whose release carries $name.tar.gz; nothing when none does. Releases of
# other things come between, so it reads up to five pages of the list, newest first.
kit_release() {
  local page list found
  for page in 1 2 3 4 5; do
    list=$(curl -fsSL "https://api.github.com/repos/$repo/releases?per_page=100&page=$page") || {
      echo "native-sim: could not read the releases of $repo" >&2; return 1; }
    found=$(printf '%s\n' "$list" \
      | grep -o "releases/download/lampos-kit-[0-9][0-9.]*/$name\.tar\.gz\"" \
      | sed 's/.*lampos-kit-//; s|/.*||' | sort -t . -k1,1n -k2,2n -k3,3n | tail -1) || true
    if [ -n "$found" ]; then echo "$found"; return; fi
    case $list in *'"tag_name"'*) ;; *) return ;; esac
  done
}
sum_of() { { sha256sum "$1" 2>/dev/null || shasum -a 256 "$1"; } | cut -d' ' -f1; }

main() { # all of it in a function: a download cut short through `curl | bash` runs nothing
case "$(uname -s)-$(uname -m)" in
  Linux-x86_64) platform=linux-x64 ;;
  Darwin-arm64) platform=macos-arm64 ;;
  *) echo "native-sim: no bundle for $(uname -s) $(uname -m); use tools/virtual-lamp-docker.sh or lm sim" >&2; exit 2 ;;
esac
name=lamp-sim-$platform
cache=${XDG_CACHE_HOME:-$HOME/.cache}/lampos-sim

if [ "${1:-}" != "" ] && [ "${1#--}" = "$1" ]; then
  bundle=$1; shift
  [ -f "$bundle" ] || { echo "native-sim: $bundle: no such file" >&2; exit 2; }
  if [ -f "$bundle.sha256" ]; then
    [ "$(cut -d' ' -f1 < "$bundle.sha256")" = "$(sum_of "$bundle")" ] \
      || { echo "native-sim: $bundle does not match its .sha256" >&2; exit 1; }
  fi
else
  version=$(kit_release)
  [ -n "$version" ] || { echo "native-sim: no kit release has a bundle yet" >&2; exit 1; }
  url=https://github.com/$repo/releases/download/lampos-kit-$version/$name.tar.gz
  bundle=$cache/$version/$name.tar.gz
  mkdir -p "$cache/$version"
  curl -fsSL -o "$bundle.sha256" "$url.sha256" \
    || { echo "native-sim: lampos-kit-$version has no checksum for $name.tar.gz" >&2; exit 1; }
  want=$(cut -d' ' -f1 < "$bundle.sha256")
  if [ ! -f "$bundle" ] || [ "$(sum_of "$bundle")" != "$want" ]; then
    echo "native-sim: downloading the virtual lamp of kit $version" >&2
    curl -fsSL -o "$bundle" "$url"
    [ "$(sum_of "$bundle")" = "$want" ] \
      || { rm -f "$bundle"; echo "native-sim: $name.tar.gz does not match its .sha256" >&2; exit 1; }
  fi
fi
mkdir -p "$cache/bin"
rm -rf "${cache:?}/bin/$name"
tar -C "$cache/bin" -xzf "$bundle"
mkdir -p -m 700 "$HOME/.lampsim"
kit=--kit
for option in "$@"; do case $option in --kit | --kit=*) kit= ;; esac; done
[ -t 0 ] || exec </dev/null # piped from curl: the lamp reads nothing of it
exec "$cache/bin/$name/lamp-sim" run "$HOME/.lampsim/native" ${kit:+"$kit"} "$@"
}

main "$@"
