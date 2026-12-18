#!/usr/bin/env bash
# tools/package-binaries.sh against a made-up build folder.
set -euo pipefail
here=$(cd "$(dirname "$0")" && pwd)
check="$here/package-binaries.sh"
work=$(mktemp -d)
trap 'rm -rf "$work"' EXIT
mkdir -p "$work/bin"
cat >"$work/list.json" <<'JSON'
{"core": ["pai-voice"], "optional": ["pai-peek"], "provisioning": [], "development": ["pai-station"]}
JSON
for name in pai-voice pai-peek pai-station; do
  printf '#!/bin/sh\n' >"$work/bin/$name" && chmod +x "$work/bin/$name"
done
touch "$work/bin/pai-voice.d"
bash "$check" "$work/list.json" "$work/bin" >/dev/null || { echo "FAIL: all classified, still refused"; exit 1; }
printf '#!/bin/sh\n' >"$work/bin/pai-new" && chmod +x "$work/bin/pai-new"
if out=$(bash "$check" "$work/list.json" "$work/bin" 2>&1); then echo "FAIL: an unclassified binary passed"; exit 1; fi
grep -q "pai-new is built but in no list" <<<"$out" || { echo "FAIL: said $out"; exit 1; }
rm "$work/bin/pai-new"
sed -i.bak 's/"pai-station"\]/"pai-station", "pai-peek"]/' "$work/list.json"
if out=$(bash "$check" "$work/list.json" "$work/bin" 2>&1); then echo "FAIL: a binary in two lists passed"; exit 1; fi
grep -q "pai-peek is in more than one list" <<<"$out" || { echo "FAIL: said $out"; exit 1; }
set +e; bash "$check" "$work/list.json" >/dev/null 2>&1; code=$?; set -e
[ "$code" -eq 2 ] || { echo "FAIL: wrong use gave $code"; exit 1; }
mkdir "$work/renamed"
echo '{"core":["pai-voice"],"optional":["lamp-update"],"provisioning":[],"development":[]}' > "$work/new.json"
cp "$work/bin/pai-voice" "$work/renamed/pai-voice"
cp "$work/bin/pai-voice" "$work/renamed/lamp-update"
bash "$check" "$work/new.json" "$work/renamed" >/dev/null
cp "$work/bin/pai-voice" "$work/renamed/lamp-update-new"
if bash "$check" "$work/new.json" "$work/renamed" >/dev/null 2>&1; then echo "FAIL: an unclassified updater binary passed"; exit 1; fi
echo "package-binaries: ok"
