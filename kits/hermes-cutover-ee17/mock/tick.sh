#!/bin/bash
# tick.sh <state folder>: the tick one on, and its row of states.tsv (the last row past the end) laid on the fake root.
set -eu
MS=$1 R=$1/root; SC=$(cat "$MS/scenario"); PIN=$(cat "$MS/pin"); n=$(( $(cat "$MS/tick") + 1 )); echo $n > "$MS/tick"
row=$(awk -F'\t' -v n=$n 'NR > 1 { last = $0; if ($1 == n) { print; found = 1; exit } } END { if (!found) print last }' "$SC/states.tsv")
IFS=$'\t' read -r _ rec ask gw oc one head old health <<< "$row"
RD=$R/var/lib/lampos-update; CK=$R/var/lib/lampos-hermes/.hermes/hermes-agent
case $rec in installed) printf '{"install":"installed","revision":%s,"at_unix_ms":1,"version":"0.22.2","commit":"%s"}' $n "$PIN";;
  failed:*) printf '{"install":"failed","revision":%s,"at_unix_ms":1,"error":"%s"}' $n "${rec#failed:}";;
  *) printf '{"install":"%s","revision":%s,"at_unix_ms":1}' "$rec" $n;; esac > "$RD/hermes-install.json"
[ "$ask" = yes ] && echo '{"version":1,"gateway":true}' > "$RD/hermes-ask.json" || rm -f "$RD/hermes-ask.json"
echo "$gw" > "$MS/units/lamp-hermes-gateway.service"; echo "$oc" > "$MS/units/lamp-openclaw-gateway.service"
echo "$one" > "$MS/units/lamp-update-harness.service"; echo "$health" > "$MS/health"
case $head in pin) mkdir -p "$CK/.git"; echo "$PIN" > "$CK/.git/HEAD";; none) rm -f "$CK/.git/HEAD";; esac
[ "$old" = yes ] && mkdir -p "$R/var/lib/lampos-hermes.old" || rm -rf "$R/var/lib/lampos-hermes.old"
