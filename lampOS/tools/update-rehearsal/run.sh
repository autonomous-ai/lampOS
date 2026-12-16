#!/usr/bin/env bash
# Run on a disposable, unpaired ARM64 Linux build VM with rootful Docker.
set -euo pipefail
[[ $(uname -sm) == 'Linux aarch64' && ! -e /opt/lampOS ]]
here=$(cd "$(dirname "$0")" && pwd)
public=${1:?supply the production update public key file}
[[ $(base64 -d <"$public" | sha256sum | cut -c1-16) == 54213f8d3aa2f241 ]]
if (( $# != 1 )); then
    [[ $# == 4 || ( $# == 5 && $5 == legacy ) ]]
    [[ $3 =~ ^[0-9a-f]{64}$ && $4 =~ ^[0-9a-f]{40}$ ]]
    [[ $(sha256sum <"$2" | cut -d' ' -f1) == "$3" ]]
    binary=$2 digest=$3 source_head=$4 legacy=${5:-}
    echo "Testing source $source_head updater $digest"
fi
work=$(mktemp -d)
image=lamp-rehearse-$(basename "$work" | tr '[:upper:]' '[:lower:]')
cleanup() {
    if [[ -n ${net:-} ]]; then docker rm -f "$net" >/dev/null || true; fi
    docker rmi "$image" >/dev/null || true
    sudo rm -rf --one-file-system -- "$work"
}
trap cleanup EXIT
SECONDS=0
docker build -t "$image" - <<'DOCKER'
FROM docker.io/library/ubuntu:24.04
RUN apt-get update && DEBIAN_FRONTEND=noninteractive apt-get install -y --no-install-recommends \
    systemd-sysv dbus python3 libasound2t64 libstdc++6 ca-certificates tzdata curl \
    && rm -rf /var/lib/apt/lists/* && truncate -s 0 /etc/machine-id
DOCKER
echo "Image prep ${SECONDS}s"
trial() {
    local n=$1 start=$SECONDS root=$work/$1 pid status=0
    # The signed files_url is HTTPS. Give nspawn its own outbound Docker
    # namespace, no published ports, host shares or host login material.
    net=$(docker run -d --network bridge "$image" sleep infinity)
    pid=$(docker inspect -f '{{.State.Pid}}' "$net")
    mkdir "$root"
    docker export "$net" | sudo tar --numeric-owner -xf - -C "$root"
    sudo install -d "$root/rehearse" "$root/etc/lampOS/update"
    base64 -d <"$public" | base64 | sudo tee "$root/etc/lampOS/update/key.pub" >/dev/null
    docker exec "$net" cat /etc/resolv.conf | sudo tee "$root/etc/resolv.conf" >/dev/null
    echo lamp-7071 | sudo tee "$root/etc/hostname" >/dev/null
    sudo install -m 0644 "$here/guest.py" "$root/rehearse/guest.py"
    if [[ -n ${binary:-} ]]; then
        sudo install -m 0755 "$binary" "$root/rehearse/candidate"
        echo "$digest" | sudo tee "$root/rehearse/digest" >/dev/null
        if [[ $legacy == legacy && $n == 21214 ]]; then
            sudo touch "$root/rehearse/check-legacy"
        fi
    fi
    sudo tee "$root/etc/systemd/system/rehearse.service" >/dev/null <<UNIT
[Unit]
Requires=dbus.socket
After=dbus.socket
SuccessAction=poweroff
FailureAction=poweroff
[Service]
Type=simple
ExecStart=/usr/bin/python3 -I -u /rehearse/guest.py $n
StandardOutput=append:/rehearse/log
StandardError=inherit
UNIT
    sudo timeout -k 20s 1800s systemd-nspawn --directory="$root" --machine="$image-$n" \
        --boot --settings=no --register=no --network-namespace-path="/proc/$pid/ns/net" \
        --resolv-conf=off --link-journal=no --console=pipe systemd.unit=rehearse.service || status=$?
    sudo cat "$root/rehearse/log" || true
    echo "21161 -> $n wall $((SECONDS-start))s guest status $status"
    docker rm -f "$net" >/dev/null
    net=
    if (( status != 0 )) || ! sudo test -f "$root/rehearse/expected"; then failed=1; fi
}
failed=0
trial 21214
trial 21208
echo "Total ${SECONDS}s"
exit "$failed"
