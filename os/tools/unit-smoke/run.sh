#!/usr/bin/env bash
# On a disposable Linux ARM64 build VM, from the repository root.
set -euo pipefail
[[ $(uname -sm) == 'Linux aarch64' ]]
engine=${ENGINE:-docker}
here=$(dirname "$0")
out=${1:-os/arm64-out}
test -s "$out/SHA256SUMS"
work=$(mktemp -d)
root=$work/root
image=lamp-unit-${work##*.}
image=$(echo "$image" | tr '[:upper:]' '[:lower:]')
cleanup() {
    if [[ -n ${cid:-} ]]; then "$engine" rm "$cid" >/dev/null || true; fi
    "$engine" rmi "$image" >/dev/null || true
    sudo rm -rf --one-file-system -- "$work"
}
trap cleanup EXIT
SECONDS=0
# Build only the OS online. No host mounts, hardware or network in the test.
"$engine" build -t "$image" - <<'DOCKER'
FROM docker.io/library/ubuntu:24.04
RUN apt-get update && DEBIAN_FRONTEND=noninteractive apt-get install -y --no-install-recommends \
    systemd-sysv dbus python3 libasound2t64 libstdc++6 ca-certificates tzdata \
    && rm -rf /var/lib/apt/lists/* && truncate -s 0 /etc/machine-id
DOCKER
cid=$("$engine" create "$image" /sbin/init)
# Docker exports the contents, leaving / owned by the directory creator.
# tmpfiles refuses a user-owned / above root-owned /run on hosted runners.
sudo install -d -o root -g root -m 0755 "$root"
"$engine" export "$cid" | sudo tar --numeric-owner -xf - -C "$root"
sudo mkdir "$root/smoke"
echo lamp-7071 | sudo tee "$root/etc/hostname" >/dev/null
sudo cp -r os/deploy/product "$root/smoke/product"
sudo cp -r "$out" "$root/smoke/bin"
sudo cp "$here/smoke.py" "$root/smoke/"
prefix=lamp
if [[ -f "$root/smoke/product/pai-npu.service" ]]; then prefix=pai; fi
sudo tee "$root/etc/systemd/system/smoke.service" >/dev/null <<UNIT
[Unit]
Description=Product unit startup check
Requires=dbus.socket
After=dbus.socket
FailureAction=poweroff
SuccessAction=poweroff
# Keep completed oneshots loaded so systemctl can read their results.
Before=${prefix}-addons.service ${prefix}-peek.service ${prefix}-play.service ${prefix}-region.service ${prefix}-apps-start.service ${prefix}-apps-folders.service
[Service]
Type=simple
ExecStart=/usr/bin/python3 -I -u /smoke/smoke.py
StandardOutput=append:/smoke/console.log
StandardError=inherit
UNIT
echo "Guest prep ${SECONDS}s"
status=0
sudo timeout -k 15s 180s systemd-nspawn --directory="$root" --machine="$image" \
    --boot --settings=no --register=no --private-network --resolv-conf=off \
    --link-journal=no --console=pipe systemd.unit=smoke.service || status=$?
# nspawn's pipe console does not reliably carry the guest journal.
sudo cat "$root/smoke/console.log"
if (( status != 0 )); then exit "$status"; fi
sudo test -f "$root/smoke/passed"
echo "Unit start smoke passed in ${SECONDS}s including guest prep"
