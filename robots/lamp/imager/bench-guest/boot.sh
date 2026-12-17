#!/bin/bash
# Run on an ARM Mac. The disk is writable and must be a disposable clone.
set -euo pipefail
umask 077
if [[ $# != 6 || ( $1 != control && $1 != normal ) ]]; then
    echo 'usage: boot.sh control|normal KERNEL BENCH_INITRD CLONE.raw SEED.iso NEW_SERIAL_LOG' >&2
    exit 2
fi
[[ $(uname -sm) == 'Darwin arm64' ]]
for file in "${@:2:4}"; do
    [[ -f $file && $file != *,* ]]
done
args='rdinit=/bench-init console=hvc0 root=/dev/vda rw rootwait fstab=no panic=-1 systemd.mask=serial-getty@hvc0.service'
if [[ $1 == control ]]; then
    args+=' systemd.unit=bench-observer.service'
fi
[[ ! -e $6 && ! -L $6 && $6 != *,* ]]
(set -C; : > "$6")
# Stock lamp-name pins its worker to CPUs 6 and 7.
vfkit --cpus 8 --memory 12288 --kernel "$2" --initrd "$3" \
    --kernel-cmdline "$args" --device "virtio-blk,path=$4" \
    --device "virtio-blk,path=$5,readonly" --device virtio-rng \
    --device "virtio-serial,logFilePath=$6"
# A clean poweroff alone also happens when the observer fails.
tr -d '\r' < "$6" | awk -v mode="$1" '
    /^BENCH:started$/ { step = 1 }
    /^BENCH:bookworm-252-ext4$/ && step == 1 { step = 2 }
    /^BENCH:control-20876$/ && step == 2 && mode == "control" { step = 3 }
    /^BENCH:completed$/ && step == (mode == "control" ? 3 : 2) { step = 4 }
    END { exit step != 4 }
'
