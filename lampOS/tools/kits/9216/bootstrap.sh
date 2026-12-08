#!/bin/bash
# Prepare on the desk Mac. Fetches artifacts only. No lamp connection or playback.
set -euo pipefail
umask 077
repo=${1:?usage: bootstrap.sh LOCAL_LAMPOS_CLONE NEW_PRIVATE_DIR}
dest=${2:?usage: bootstrap.sh LOCAL_LAMPOS_CLONE NEW_PRIVATE_DIR}
mkdir -m 700 "$dest"
here=$(cd "$(dirname "$0")" && pwd)
cp -R "$here"/{bootstrap.sh,stage.sh,board.py,capture.py,row.py,report.py,test_kit.py,README.md,cases.json,clips,SHA256SUMS} "$dest/"
mkdir "$dest/scorer"
for f in score.py kr3_room.py kr3_decode.py acoustic.py; do
    git -C "$repo" show "5657c4f81fd09b7a2897c5f03c691f53d7df8cf2:lampOS/tools/experience-eval/$f" > "$dest/scorer/$f"
done
gh api repos/autonomous-ai/lampOS/actions/artifacts/16145657749/zip > "$dest/artifact.zip"
cd "$dest"
echo 'd2efe4913c0785e9e7f2c4c4dbe452ca5218b17db7da13172567171123fa36a9  artifact.zip' | shasum -a 256 -c -
unzip -p artifact.zip TREE | grep -Fxq '76c62ef9ba9b9907334951f49466b51a68fe1ec6'
unzip -p artifact.zip lamp-voice > lamp-voice
shasum -a 256 -c SHA256SUMS
