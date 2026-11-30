#!/usr/bin/env bash
# device-tests.sh — send this lamp's factory record to the Device Tests API
# (campaign-api.autonomous.ai/api/v1/device-tests, runs kept 90 days), so the
# team can read every lamp's runs in one place (kyle-aus, 30 Nov).
#
#   device-tests.sh MODE OVERALL STARTED   as root; factory-run.sh calls it
#                                          at the end of each run (pass or fail)
#
# MODE unset or selftest, OVERALL pass or fail, STARTED the run's start in
# epoch seconds. The whole of /var/lib/lamp-test/factory.env goes as the
# payload (one key per line: the build, each step, the servos' register 85 and
# firmware, the MAC addresses); `mac` is the lamp's name (lamp-1a2b), as the
# API asks, and device_type 13 is Lamp.
#
# The key: /run/lamp-test/device-tests.key (tmpfs, so it is gone at the next
# boot and the reset: never shipped in a lamp), put there by the bench kit from
# the Mac's ~/.factory-lamp/device-tests.key. Never commit the key. Without it,
# or without internet (an unset lamp on its own hotspot), nothing is sent and
# it prints why; the next run sends the whole record again.
# Prints one line, DEVICE_TESTS_SENT=..., for the record.
set -uo pipefail
MODE=${1:?mode}; OVERALL=${2:?overall}; STARTED=${3:-$(date +%s)}
REC=${DEVICE_TESTS_RECORD:-/var/lib/lamp-test/factory.env}
KEY_FILE=${DEVICE_TESTS_KEY_FILE:-/run/lamp-test/device-tests.key}
URL=${DEVICE_TESTS_URL:-https://campaign-api.autonomous.ai/api/v1/device-tests}
now() { date '+%F %T %z'; }
[[ -s $KEY_FILE ]] || { echo "DEVICE_TESTS_SENT=no (no key in $KEY_FILE) $(now)"; exit 0; }
[[ -s $REC ]] || { echo "DEVICE_TESTS_SENT=no (no $REC) $(now)"; exit 0; }
payload=$(jq -Rn '[inputs | capture("^(?<key>[A-Z][A-Z0-9_]*)=(?<value>.*)$")?] | from_entries' <"$REC") \
  || { echo "DEVICE_TESTS_SENT=no (the record could not be read) $(now)"; exit 0; }
run=$(jq -n --arg mac "$(hostname)" --arg build "$(jq -r '.BUILD // ""' <<<"$payload")" \
  --arg overall "$OVERALL" --arg note "${DEVICE_TESTS_NOTE:-factory $MODE}" \
  --arg started "$(date -u -d "@$STARTED" +%Y-%m-%dT%H:%M:%SZ)" \
  --argjson dur "$(( $(date +%s) - STARTED ))" --argjson payload "$payload" \
  '{device_type: 13, mac: $mac, build: $build, started_at: $started, duration_s: $dur,
    overall: $overall, is_baseline: false, note: $note, payload: $payload}')
# The key goes in a header read from a file descriptor, never on a command line.
resp=$(curl -sS -m 30 --retry 2 -w '\n%{http_code}' -X POST "$URL" \
  -H @<(printf 'x-api-key: %s\n' "$(cat "$KEY_FILE")") -H 'Content-Type: application/json' \
  --data-binary @- <<<"$run" 2>&1)
code=${resp##*$'\n'}; body=${resp%$'\n'*}
id=$(jq -r '.data.id // empty' <<<"$body" 2>/dev/null)
if [[ $code == 200 && -n $id ]]; then
  echo "DEVICE_TESTS_SENT=$id ($MODE $OVERALL) $(now)"
else
  echo "DEVICE_TESTS_SENT=FAIL http $code: $(head -c 160 <<<"$body" | tr '\n' ' ') $(now)"
fi
exit 0
