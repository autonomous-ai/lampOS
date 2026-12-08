#!/bin/sh
# Run beside the verified candidate lamp-voice, receipt and summarizer.
# This invokes the probe subcommand only. Output goes to a new directory.
set -eu
umask 077
if [ "$#" -ne 2 ]; then
    echo "usage: http-tail-probe.sh SECOND_CONFIG NEW_RESULT_DIRECTORY" >&2
    exit 2
fi
config=$(realpath "$1")
out=$(realpath -m "$2")
kit=$(CDPATH='' cd -- "$(dirname -- "$0")" && pwd)
cd "$kit"
sha256sum -c SHA256SUMS
./lamp-voice probe-cascade --http-tail --check
mkdir "$out"
systemctl show lamp-voice.service -p ActiveState -p MainPID -p InvocationID -p NRestarts > "$out/service.before"
run_block() {
    number=$1
    enabled=$2
    half=$3
    echo "block=$number tail=$enabled half=$half"
    LAMP_RELAY_ROUTES=off LAMP_SECOND_CHAT_HTTP_TAIL="$enabled" \
        timeout 5m ./lamp-voice probe-cascade --http-tail "$config" "$half" \
        > "$out/$number.log" 2>&1
}
run_block 1 off first
run_block 2 on first
run_block 3 off second
run_block 4 on second
systemctl show lamp-voice.service -p ActiveState -p MainPID -p InvocationID -p NRestarts > "$out/service.after"
python3 -I "$kit/http-tail-report.py" "$out" > "$out/report.txt"
cat "$out/report.txt"
diff -u "$out/service.before" "$out/service.after"
