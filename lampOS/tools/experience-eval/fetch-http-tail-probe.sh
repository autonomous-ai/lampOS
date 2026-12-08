#!/bin/sh
# Assemble the counts-only dbda probe on a Mac or Linux host with authenticated gh.
# Optional second argument uses an already downloaded, checksum-verified-by-this-script ZIP.
set -eu
umask 077
if [ "$#" -lt 1 ] || [ "$#" -gt 2 ]; then
    echo 'usage: fetch-http-tail-probe.sh NEW_KIT_DIR [ARM64_ARTIFACT.zip]' >&2
    exit 2
fi
repo=autonomous-ai/lampOS
head=98c9a04d630b27eff5255e3f314efe37f29fc1b9
tree=54585401680e465e7711ede4b12e7b865fd03d94
new=$1
zip=${2:-}
scratch=$(mktemp -d)
trap 'rm -rf "$scratch"' EXIT
if [ -z "$zip" ]; then
    zip=$scratch/arm64.zip
    gh api "repos/$repo/actions/artifacts/16158160551/zip" > "$zip"
fi
actual=$(shasum -a 256 "$zip" | cut -d ' ' -f 1)
[ "$actual" = "192f2ff41c1a75d51ea24c27cbe641b48ab7169f6463b2e526f8a5be4421202c" ] || { echo 'wrong ARM64 artifact digest' >&2; exit 1; }
[ "$(unzip -p "$zip" TREE)" = "$tree" ] || { echo 'wrong built tree' >&2; exit 1; }
unzip -p "$zip" lamp-voice > "$scratch/lamp-voice"
for name in http-tail-probe.sh http-tail-report.py; do
    gh api -H 'Accept: application/vnd.github.raw+json' \
        "repos/$repo/contents/lampOS/tools/experience-eval/$name?ref=$head" > "$scratch/$name"
done
cat > "$scratch/SHA256SUMS" <<'SUMS'
7a262230dddb233366306bb46791cae81793c1dbc574076e87281f8a96c93c68  lamp-voice
e86e2fee1a25ff8577b989aea5cfa050f118a8b10682d33ad8fe9c5099cdec18  http-tail-probe.sh
37eddb7b93309bcca22f0c5bffc727aff2bd22882283fe4f000a1b5a28ae84f6  http-tail-report.py
SUMS
(cd "$scratch" && shasum -a 256 -c SHA256SUMS)
mkdir "$new"
chmod 755 "$scratch/lamp-voice" "$scratch/http-tail-probe.sh"
cp -p "$scratch/lamp-voice" "$scratch/http-tail-probe.sh" "$scratch/http-tail-report.py" "$scratch/SHA256SUMS" "$new/"
echo "Verified probe for $head in $new"
