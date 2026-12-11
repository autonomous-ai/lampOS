#!/usr/bin/env bash
# The virtual lamp on this computer with no Docker and no build:
#
#     curl -fsSL https://raw.githubusercontent.com/autonomous-ai/lampOS/lamp-voice/lampOS/tools/native-sim.sh | bash
#     lampOS/tools/native-sim.sh [BUNDLE.tar.gz] [lamp-sim run options...]
#
# With no bundle named, it fetches the one on the highest kit version's release that has this
# computer's (Linux x86_64 or macOS arm64) and checks it against the release's .sha256. The kit's door is on
# 127.0.0.1:8765: `export LAMP=127.0.0.1:8765`, then `lm hello`. For the lamp's camera, microphone
# and speaker, open the link it prints in your browser and say yes (--no-page for none of the three).
set -euo pipefail
repo=autonomous-ai/lampOS

# Every kit version tagged, highest first. The tags, not the releases' list: that list is by date
# (an older line's release may be the newer one), comes in pages, and weighs 16 MB a page.
kit_versions() {
  local refs
  refs=$(curl -fsSL "https://api.github.com/repos/$repo/git/matching-refs/tags/lampos-kit-") || {
    echo "native-sim: could not read the kit versions of $repo" >&2; return 1; }
  printf '%s\n' "$refs" | grep -o 'refs/tags/lampos-kit-[0-9][0-9.]*"' | sed 's/.*lampos-kit-//; s/"$//' \
    | sort -t . -k1,1nr -k2,2nr -k3,3nr || true
}
sum_of() { { sha256sum "$1" 2>/dev/null || shasum -a 256 "$1"; } | cut -d' ' -f1; }

main() { # all of it in a function: a download cut short through `curl | bash` runs nothing
case "$(uname -s)-$(uname -m)" in
  Linux-x86_64) platform=linux-x64 ;;
  Darwin-arm64) platform=macos-arm64 ;;
  *) echo "native-sim: no bundle for $(uname -s) $(uname -m); run lm sim" >&2; exit 2 ;;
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
  versions=$(kit_versions)
  mkdir -p "$cache"
  bundle=
  for version in $(printf '%s\n' "$versions" | head -n 20); do
    url=https://github.com/$repo/releases/download/lampos-kit-$version/$name.tar.gz
    # The checksum is attached with its bundle: a release with none carries no bundle.
    code=$(curl -sSL -o "$cache/sum" -w '%{http_code}' "$url.sha256") || code=failed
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
exec "$cache/bin/$name/lamp-sim" run "$HOME/.lampsim/native" ${kit:+"$kit"} ${page:+"$page"} "$@"
}

main "$@"
