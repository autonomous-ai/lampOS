#!/bin/bash
# Append a newc archive without changing the generic initrd or its scripts.
set -euo pipefail
umask 077
if [[ $# != 2 && $# != 3 ]]; then
    echo 'usage: prepare-initrd.sh INITRD OUTPUT [PATH/TO/i2c-stub.ko]' >&2
    exit 2
fi
if [[ $# == 3 ]]; then
    [[ ${3##*/} == i2c-stub.ko && -f $3 && -s $3 && ! -L $3 ]] || exit 2
fi
set -C
{
    cat "$1"
    # Linux scans for an uncompressed newc header on a four-byte boundary.
    size=$(wc -c < "$1")
    for ((i = size % 4; i && i < 4; ++i)); do
        printf '\0'
    done
    if [[ $# == 3 ]]; then
        (cd "$(dirname "$3")" && printf '%s\n' i2c-stub.ko | cpio -o -H newc)
    fi
    cd "$(dirname "$0")"
    printf '%s\n' bench-init bench-hook bench-observe | cpio -o -H newc
} > "$2"
