#!/usr/bin/env bash
# Tests for vision-session.sh with no lamp: a stand-in systemctl holds the
# product's eyes unit and journalctl says the eyes are recording.
# Run: os/tools/vision-session-test.sh
# shellcheck disable=SC2016 # single quotes on purpose: $1 is the inner bash's, $PAI_EYES_VISITS the unit's
set -uo pipefail

SCRIPT=$(cd "$(dirname "$0")" && pwd)/vision-session.sh
T=$(mktemp -d)
trap 'rm -rf "$T"' EXIT
fails=0
check() { # check WHAT CONDITION...
  local what=$1; shift
  if "$@"; then echo "ok: $what"; else echo "FAIL: $what"; fails=$((fails + 1)); fi
}

cat >"$T/systemctl" <<'STAND_IN'
#!/usr/bin/env bash
echo "$*" >>"$FAKE_DIR/systemctl.args"
case $1 in
  cat) cat <<'UNIT'
# /etc/systemd/system/pai-eyes.service
[Service]
User=pai
ExecStart=/opt/pai/eyes/current/pai-eyes --lock-directory /run/pai-locks/camera --usb 01da:5875 --people /var/lib/pai-eyes/people.json --who-socket /run/pai-eyes/who.sock --known-file /run/pai-eyes/known --photo-dir /run/pai-photos $PAI_EYES_VISITS
UNIT
  ;;
  is-active) echo active ;;
esac
STAND_IN
cat >"$T/journalctl" <<'STAND_IN'
#!/usr/bin/env bash
echo "Dec 02 lamp-6baf pai-eyes[1]: pai-eyes: recording each look in /var/lib/pai-eyes/record/1764650000000"
STAND_IN
printf '#!/bin/sh\n' >"$T/pai-eyes"
chmod +x "$T/systemctl" "$T/journalctl" "$T/pai-eyes"
export FAKE_DIR=$T SYSTEMCTL=$T/systemctl JOURNALCTL=$T/journalctl DROPIN_DIR=$T/dropins RECORDS=$T/record EVAL_PEOPLE=$T/eval-people.json

out=$(bash "$SCRIPT" start "$T/pai-eyes" 2>&1)
check "start says the eyes are recording" grep -q 'recording each look in' <<<"$out"
dropin=$T/dropins/zz-vision-record.conf
check "start writes the drop-in" test -f "$dropin"
line=$(sed -n 's/^ExecStart=\(..*\)$/\1/p' "$dropin")
check "the drop-in clears the unit's ExecStart first" grep -qx 'ExecStart=' "$dropin"
check "the test build runs" grep -q "^$T/pai-eyes --lock-directory" <<<"$line"
check "the session's own people" grep -q -- "--people $T/eval-people.json" <<<"$line"
check "the session's own who socket" grep -q -- '--who-socket /run/pai-eyes/eval-who.sock' <<<"$line"
check "the session's own who service on the bus" grep -qx 'Environment=PAI_EYES_WHO_SERVICE=eyes/eval_who' "$dropin"
check "no known file" bash -c '! grep -q -- --known-file <<<"$1"' _ "$line"
check "the lamp's people untouched" bash -c '! grep -q -- "pai-eyes/people.json" <<<"$1"' _ "$line"
check "recording on, at the end" grep -q -- '--record on$' <<<"$line"
check "the rest kept" grep -q -- '--photo-dir /run/pai-photos $PAI_EYES_VISITS' <<<"$line"
check "reloaded and restarted" grep -q 'restart pai-eyes.service' "$T/systemctl.args"

out=$(bash "$SCRIPT" start "$T/pai-eyes" 2>&1)
check "a second start is refused" grep -q 'set up already' <<<"$out"

mkdir -p "$T/record/1764650000000/frames"
: >"$T/record/1764650000000/frames/000001.jpg"
printf '{}\n{}\n' >"$T/record/1764650000000/looks.jsonl"
out=$(bash "$SCRIPT" status 2>&1)
check "status counts the newest recording" grep -q '1 frames, 2 looks, 0 timeline lines' <<<"$out"

: >"$T/eval-people.json"
out=$(bash "$SCRIPT" stop 2>&1)
check "stop removes the drop-in" test ! -e "$dropin"
check "stop says the product's eyes run" grep -q "the product's eyes: active" <<<"$out"
check "stop warns of recordings left on the lamp" grep -q '1 recording(s) of people' <<<"$out"
check "stop warns of the session's face prints left" grep -q "face prints are still on this lamp" <<<"$out"
rm -rf "$T/record" "$T/eval-people.json"
bash "$SCRIPT" start "$T/pai-eyes" >/dev/null 2>&1
out=$(bash "$SCRIPT" stop 2>&1)
check "nothing left, no warning" bash -c '! grep -q warning <<<"$1"' _ "$out"

out=$(bash "$SCRIPT" start "$T/missing" 2>&1)
check "a missing build is refused" grep -q 'is not an executable' <<<"$out"

echo "$fails failed"
[[ $fails -eq 0 ]]
