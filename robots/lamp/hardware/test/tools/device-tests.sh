#!/usr/bin/env bash
# device-tests.sh — send this lamp's factory record to the Device Tests API
# (campaign-api.autonomous.ai/api/v1/device-tests, runs kept 90 days), so the
# team can read every lamp's runs in one place (kyle-aus, 30 Nov).
#
#   device-tests.sh MODE OVERALL STARTED   as root; factory-run.sh calls it
#                                          at the end of each run (pass or fail)
#
# MODE unset or selftest, OVERALL pass or fail, STARTED the run's start in
# epoch seconds (DEVICE_TESTS_ENDED its end, for one sent later by
# results.py; now otherwise). The whole of /var/lib/lamp-test/factory.env goes as the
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
#
# One check done by hand, outside a factory run (a head-pad re-test, a pin
# change, a servo stress re-run), is sent the same way so it is not lost:
#
#   device-tests.sh check NAME OVERALL PAYLOAD.json [STARTED]
#
# NAME a short word (head-pads, servo-stress, speaker), OVERALL pass, fail or
# partial, PAYLOAD.json a JSON object with the details ({"name": NAME} is
# added). The note is `check NAME`, or DEVICE_TESTS_NOTE. It runs on the lamp
# (key in /run/lamp-test) or on the Mac (key in ~/.factory-lamp), where
# DEVICE_TESTS_MAC=lamp-1a2b names the lamp and DEVICE_TESTS_BUILD its build.
set -uo pipefail
MODE=${1:?mode}
if [[ $MODE == check ]]; then
  NAME=${2:?name}; OVERALL=${3:?overall}; PAYLOAD_FILE=${4:?payload.json}; STARTED=${5:-$(date +%s)}
else
  OVERALL=${2:?overall}; STARTED=${3:-$(date +%s)}
fi
REC=${DEVICE_TESTS_RECORD:-/var/lib/lamp-test/factory.env}
KEY_FILE=${DEVICE_TESTS_KEY_FILE:-/run/lamp-test/device-tests.key}
[[ -s $KEY_FILE || -n ${DEVICE_TESTS_KEY_FILE:-} ]] || KEY_FILE=${HOME:-~}/.factory-lamp/device-tests.key
URL=${DEVICE_TESTS_URL:-https://campaign-api.autonomous.ai/api/v1/device-tests}
now() { date '+%F %T %z'; }
# GNU date on the lamp, BSD date on the Mac.
iso() { date -u -d "@$1" +%Y-%m-%dT%H:%M:%SZ 2>/dev/null || date -u -r "$1" +%Y-%m-%dT%H:%M:%SZ; }
[[ -s $KEY_FILE ]] || { echo "DEVICE_TESTS_SENT=no (no key in $KEY_FILE) $(now)"; exit 0; }
if [[ $MODE == check ]]; then
  payload=$(jq -ce --arg name "$NAME" 'select(type == "object") | {name: $name} + .' "$PAYLOAD_FILE") \
    || { echo "DEVICE_TESTS_SENT=no ($PAYLOAD_FILE is not a JSON object) $(now)"; exit 0; }
  build=${DEVICE_TESTS_BUILD:-$( [[ -s $REC ]] && sed -n 's/^BUILD=//p' "$REC" | tail -1 )}
  note=${DEVICE_TESTS_NOTE:-check $NAME}; MODE="check $NAME"
else
  [[ -s $REC ]] || { echo "DEVICE_TESTS_SENT=no (no $REC) $(now)"; exit 0; }
  payload=$(jq -Rn '[inputs | capture("^(?<key>[A-Z][A-Z0-9_]*)=(?<value>.*)$")?] | from_entries' <"$REC") \
    || { echo "DEVICE_TESTS_SENT=no (the record could not be read) $(now)"; exit 0; }
  build=$(jq -r '.BUILD // ""' <<<"$payload"); note=${DEVICE_TESTS_NOTE:-factory $MODE}
fi
run=$(jq -n --arg mac "${DEVICE_TESTS_MAC:-$(hostname)}" --arg build "$build" \
  --arg overall "$OVERALL" --arg note "$note" \
  --arg started "$(iso "$STARTED")" \
  --argjson dur "$(( ${DEVICE_TESTS_ENDED:-$(date +%s)} - STARTED ))" --argjson payload "$payload" \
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
