#!/bin/bash
# Runs ON the lamp, after lamp/call.sh (it brings call()): undoes prepare.sh from /run/lampos-eval/undo.txt, and
# cancels only the reminders and timers the run made (ids above the one recorded at its start). Safe to run twice.
# Never reboots, never touches journald, never rm: the kit's own files are moved aside (mv -n) into
# /run/lampos-eval/aside (#9784: the team's put-back rule).
set -u
U=/run/lampos-eval
type call >/dev/null 2>&1 || { echo "RESTORE-INCOMPLETE: call() missing (send lamp/call.sh first)"; exit 9; }
aside() { sudo -n mkdir -p $U/aside && sudo -n mv -n "$1" "$U/aside/$(basename "$1").$(date +%s%N)"; }
if sudo -n grep -q voice-zone-bound $U/undo.txt 2>/dev/null; then
  aside /run/systemd/system/lamp-voice.service.d/zzzz-eval-zone.conf
  sudo -n systemctl daemon-reload; sudo -n systemctl restart lamp-voice; sleep 8
  echo "zone bind moved aside; lamp-voice $(systemctl is-active lamp-voice)"
fi
# Test-made reminders and timers: every pending item with an id above the run's starting id is ours.
above() { python3 -c '
import json, sys
start = int(sys.argv[1])
d = json.loads(sys.stdin.read() or "{}")
items = (d.get("result") or {}).get("items") or []
print(" ".join(str(it["id"]) for it in items if int(it.get("id", 0)) > start))' "$1"; }
START=$(sudo -n cat $U/start-max-id 2>/dev/null || echo "")
if [ -n "$START" ]; then
  for id in $(call list_reminders '{"after_id":0}' '{"everyone":true}' | above "$START"); do
    echo "cancel test-made $id: $(call cancel_reminder "{\"id\":$id}" '{"everyone":true}' | cut -c1-120)"
  done
  left=$(call list_reminders '{"after_id":0}' '{"everyone":true}' | above "$START")
  echo "TEST-MADE-LEFT $(echo $left | wc -w | tr -d ' ')${left:+ ($left)}"
else
  echo "TEST-MADE-LEFT 0 (no start id: the run made none)"
fi
sudo -n test -f $U/undo.txt && aside $U/undo.txt
# Check, don't trust: no eval drop-in left.
echo "lamp-voice drop-ins: $(ls /run/systemd/system/lamp-voice.service.d 2>/dev/null | tr '\n' ' ')"
echo "lamp-name drop-ins: $(ls /run/systemd/system/lamp-name.service.d 2>/dev/null | tr '\n' ' ')"
ls /run/systemd/system/lamp-voice.service.d 2>/dev/null | grep -q zzzz-eval-zone && echo "RESTORE-INCOMPLETE: the zone bind is still there"
echo "RESTORE-DONE $(date +%T)"
