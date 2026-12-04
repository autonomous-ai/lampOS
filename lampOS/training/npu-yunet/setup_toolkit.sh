#!/bin/bash
# Turn the fetched docker_images_v2.0.x.zip into a rootless udocker container
# named "acuity" (ubuntu-npu:v2.0.10.2, ACUITY 6.30.22), without Docker, root
# or anything installed outside $SN, and with the disk kept low:
#   outer zip (2.9 GB, hash checked) -> inner tar.zip (2.9 GB), outer deleted
#   -> the 7.9 GB docker-save TAR streamed straight into `udocker load -i -`
#      (its SHA-256 checked on the way), inner zip deleted
#   -> `udocker create`, then the image's layers removed (`udocker rmi`).
# Peak about 16 GB; about 8 GB left (the container's root).
#
# Usage: setup_toolkit.sh <SN>   (SN holds dl/, venv/ with udocker, udocker/)
set -euo pipefail
SN=${1:?usage: setup_toolkit.sh <SN>}
. "$SN/env.sh"
export UDOCKER_TMP=$SN/tmp
UD="$SN/venv/bin/udocker --allow-root"
PY="$SN/venv/bin/python -I"
ZIP=$SN/dl/docker_images_v2.0.x.zip
ZIP_SHA=d876a96a74905b92d09ae5681256dd5fc6c430b0ebbd612097142473ec87e287
INNER_SHA=c804d08e6499883b51b32443c7e470fbf03eb894e08946e7326fcca0c628f5f8
TAR_SHA=7d150a626e588cdae872e700a1616f9ce831c97ce57765e1c3baf0a7591641d6

if $UD ps 2>/dev/null | grep -q "'acuity'"; then echo "container acuity exists"; exit 0; fi

cd "$SN/dl"
if [ -f "$ZIP" ]; then
  echo "$ZIP_SHA  $ZIP" | sha256sum -c -
  $PY - "$ZIP" <<'EOF'
import sys, zipfile
z = zipfile.ZipFile(sys.argv[1])
for i in z.infolist():
    print(f"{i.file_size:>14} {i.compress_type} {i.filename}")
    if i.filename.endswith(".tar.zip") or not i.filename.endswith(".zip"):
        z.extract(i, ".")
EOF
  rm -f "$ZIP" docker_images_v2.0.x/*.deb docker_images_v2.0.x/*.png
fi
INNER=$(find . -name 'ubuntu-npu_v2.0.10.2.tar.zip' | head -1)
echo "$INNER_SHA  $INNER" | sha256sum -c -

# Stream the TAR out of the inner zip into udocker and a hash at once.
mkfifo tarpipe
( $PY - "$INNER" <<'EOF'
import shutil, sys, zipfile
z = zipfile.ZipFile(sys.argv[1])
name = [n for n in z.namelist() if n.endswith(".tar")][0]
with z.open(name) as src, open("tarpipe", "wb") as dst:
    shutil.copyfileobj(src, dst, 8 << 20)
EOF
) &
tee >(sha256sum > tar.sha256) < tarpipe | $UD load -i -
wait
rm -f tarpipe
sleep 2
got=$(cut -d' ' -f1 tar.sha256)
[ "$got" = "$TAR_SHA" ] || { echo "TAR sha256 $got is not $TAR_SHA" >&2; exit 1; }
echo "TAR sha256 OK: $got"
rm -f "$INNER"

# udocker names the loaded image after its config digest, tag v2.0.10.2.
IMAGE=$($UD images | awk 'NR > 1 && /:v2\.0\.10\.2/ {print $1; exit}')
echo "image: $IMAGE"
$UD create --name=acuity "$IMAGE"
$UD setup --execmode=P1 acuity
$UD rmi "$IMAGE"
du -sh "$SN/udocker"
