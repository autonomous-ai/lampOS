#!/bin/bash
# Append a newc archive without changing the generic initrd or its scripts.
set -euo pipefail
umask 077
test "$#" -eq 2 || { echo 'usage: prepare-initrd.sh INITRD OUTPUT' >&2; exit 2; }
set -C
{
    cat "$1"
    # Linux scans for an uncompressed newc header on a four-byte boundary.
    size=$(wc -c < "$1")
    for ((i = size % 4; i && i < 4; ++i)); do
        printf '\0'
    done
    cd "$(dirname "$0")"
    printf '%s\n' bench-init bench-hook bench-observe | cpio -o -H newc
} > "$2"
