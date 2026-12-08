#!/bin/bash
# Runs ON the lamp, after lamp/call.sh (it brings call()): reads the state a run must start from and puts back after.
# Changes nothing except, with mark, recording the highest reminder id in /run/lampos-eval/start-max-id (so
# restore.sh cancels only what the run makes).
#   precheck.sh            reads
#   precheck.sh mark       also records the starting id and refuses (exit 3) if a reminder or timer is due in 60 min
set -u
U=/run/lampos-eval
type call >/dev/null 2>&1 || { echo "REFUSE: call() missing (send lamp/call.sh first)"; exit 9; }
echo "time $(date +%s.%N | cut -c1-14) build $(sudo -n grep -o -E '"sequence": *[0-9]+' /var/lib/lampos-update/state.json | head -n 1 | grep -o -E '[0-9]+$')"
echo "volume $(call volume_level '{}' '{"everyone":true}' | grep -o -E '"volume":[0-9]+')"
echo "softvol $(amixer -c 0 sget Speaker 2>/dev/null | grep -o -E '\[[0-9]+%\]' | head -n 1) $(amixer -c 2 sget Speaker 2>/dev/null | grep -o -E '\[[0-9]+%\]' | head -n 1)"
echo "lamp-name drop-ins: $(ls /run/systemd/system/lamp-name.service.d 2>/dev/null | tr '\n' ' ')"
echo "lamp-voice drop-ins: $(ls /run/systemd/system/lamp-voice.service.d 2>/dev/null | tr '\n' ' ')"
echo "voice $(systemctl is-active lamp-voice) name $(systemctl is-active lamp-name) policy $(systemctl is-active lamp-policy)"
page=$(call list_reminders '{"after_id":0}' '{"everyone":true}')
echo "$page" | python3 -c '
import json, sys, time
d = json.loads(sys.stdin.read() or "{}")
items = (d.get("result") or {}).get("items") or []
print("pending reminders and timers:", len(items), "max id:", max([int(i.get("id", 0)) for i in items] or [0]))
for it in items:
    print("  id", it.get("id"), "kind", it.get("kind"), "due", it.get("due_clock"), it.get("due_day"))'
if [ "${1:-}" = mark ]; then
  sudo -n mkdir -p $U
  maxid=$(echo "$page" | python3 -c '
import json, sys
d = json.loads(sys.stdin.read() or "{}")
r = d.get("result") or {}
ids = [int(i.get("id", 0)) for i in (r.get("items") or [])] + [int(x.get("id", 0)) for x in (r.get("said_recently") or []) if isinstance(x, dict) and x.get("id")]
print(max(ids or [0]))')
  echo "$maxid" | sudo -n tee $U/start-max-id >/dev/null
  echo "start max id recorded: $maxid"
  soon=$(echo "$page" | python3 -c '
import json, sys, datetime
d = json.loads(sys.stdin.read() or "{}")
items = (d.get("result") or {}).get("items") or []
now = datetime.datetime.now()
n = 0
for it in items:
    c, day = it.get("due_clock"), it.get("due_day")
    if not c: continue
    h, m = map(int, c.split(":"))
    due = now.replace(hour=h, minute=m, second=0, microsecond=0)
    if day not in ("today", None) and day != now.strftime("%Y-%m-%d"): continue
    if 0 <= (due - now).total_seconds() <= 3600: n += 1
print(n)')
  [ "$soon" = "0" ] || { echo "REFUSE: $soon reminder(s) or timer(s) due within 60 min"; exit 3; }
fi
