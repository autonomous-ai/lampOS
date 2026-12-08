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
head=1ad671d9865c2a2acb6d7c0f4dc44ac07abd1a56
tree=98a5605ecd7dfeaefc31126ce568b7fe2c4438ee
new=$1
zip=${2:-}
scratch=$(mktemp -d)
trap 'rm -rf "$scratch"' EXIT
if [ -z "$zip" ]; then
    zip=$scratch/arm64.zip
    gh api "repos/$repo/actions/artifacts/16155285014/zip" > "$zip"
fi
actual=$(shasum -a 256 "$zip" | cut -d ' ' -f 1)
[ "$actual" = "31591ee0f243ebc969a971895f410002118c02d0c50e3bdc22f960fd32e7718f" ] || { echo 'wrong ARM64 artifact digest' >&2; exit 1; }
[ "$(unzip -p "$zip" TREE)" = "$tree" ] || { echo 'wrong built tree' >&2; exit 1; }
unzip -p "$zip" lamp-voice > "$scratch/lamp-voice"
for name in http-tail-probe.sh http-tail-report.py; do
    gh api -H 'Accept: application/vnd.github.raw+json' \
        "repos/$repo/contents/lampOS/tools/experience-eval/$name?ref=$head" > "$scratch/$name"
done
cat > "$scratch/SHA256SUMS" <<'SUMS'
cb1118eb847ca2a33dfca137802cfcf4b71c5cc2c6c43409ca4fb3105e35e3b8  lamp-voice
868e104553f617ebc169fb9b122b88a0335624829883d2171b4558782c04859a  http-tail-probe.sh
3b67e112a58139daa54ff6f51c0accdf4b98281a0135c73eafc9ee8768c66171  http-tail-report.py
SUMS
(cd "$scratch" && shasum -a 256 -c SHA256SUMS)
mkdir "$new"
chmod 755 "$scratch/lamp-voice" "$scratch/http-tail-probe.sh"
cp -p "$scratch/lamp-voice" "$scratch/http-tail-probe.sh" "$scratch/http-tail-report.py" "$scratch/SHA256SUMS" "$new/"
echo "Verified probe for $head in $new"
