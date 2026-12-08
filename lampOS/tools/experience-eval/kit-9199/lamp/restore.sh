#!/bin/bash
# Runs ON lamp-dbda: undoes prepare.sh from /run/lampos-eval/undo.txt, and cancels only the reminders and timers the
# run made (ids above the one recorded at its start). Safe to run twice. Never reboots, never touches journald.
set -u
U=/run/lampos-eval
A=/var/tmp/actions-call-1128.py
call() { sudo -n -u lampos python3 - "$@" < $A 2>&1; }
if sudo -n grep -q voice-zone-bound $U/undo.txt 2>/dev/null; then
  sudo -n rm -f /run/systemd/system/lamp-voice.service.d/zzzz-eval-zone.conf
  sudo -n systemctl daemon-reload; sudo -n systemctl restart lamp-voice; sleep 8
  echo "zone bind removed; lamp-voice $(systemctl is-active lamp-voice)"
fi
if sudo -n test -f $U/zz-trial-heylamp4.conf.saved; then
  sudo -n mkdir -p /run/systemd/system/lamp-name.service.d
  sudo -n mv $U/zz-trial-heylamp4.conf.saved /run/systemd/system/lamp-name.service.d/zz-trial-heylamp4.conf
  sudo -n systemctl daemon-reload; sudo -n systemctl restart lamp-name; sleep 6
  echo "heylamp-4 trial restored: $(sudo -n journalctl -u lamp-name -n 30 --no-pager -o cat | grep 'lamp-name: started' | tail -n 1 | grep -o -E 'models=[^ ]+')"
fi
# Test-made reminders and timers: every pending item with an id above the run's starting id is ours.
START=$(sudo -n cat $U/start-max-id 2>/dev/null || echo "")
if [ -n "$START" ]; then
  page=$(call list_reminders '{"after_id":0}' '{"everyone":true}')
  echo "$page" | python3 -c '
import json, sys
start = int(sys.argv[1])
d = json.loads(sys.stdin.read() or "{}")
items = (d.get("result") or {}).get("items") or []
print(" ".join(str(it["id"]) for it in items if int(it.get("id", 0)) > start))' "$START" | tr " " "\n" | while read -r id; do
    [ -n "$id" ] && echo "cancel test-made $id: $(call cancel_reminder "{\"id\":$id}" '{"everyone":true}' | cut -c1-120)"
  done
fi
sudo -n rm -f $U/undo.txt
# Check, don't trust: both trial drop-ins as found, no eval drop-in left.
echo "lamp-voice drop-ins: $(ls /run/systemd/system/lamp-voice.service.d 2>/dev/null | tr '\n' ' ')"
echo "lamp-name drop-ins: $(ls /run/systemd/system/lamp-name.service.d 2>/dev/null | tr '\n' ' ')"
ls /run/systemd/system/lamp-voice.service.d 2>/dev/null | grep -q zzzz-eval-zone && echo "RESTORE-INCOMPLETE: the zone bind is still there"
echo "RESTORE-DONE $(date +%T)"
