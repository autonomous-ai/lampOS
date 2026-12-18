#!/bin/bash
# Runs ON the lamp, after lamp/call.sh (it brings call()): undoes prepare.sh from /run/pai-eval/undo.txt, and
# cancels only timers with this kit's numeric creation receipts. Safe to run twice.
# Never reboots, never touches journald, never rm: the kit's own files are moved aside (mv -n) into
# /run/pai-eval/aside (#9784: the team's put-back rule).
set -u
U=/run/pai-eval
type call >/dev/null 2>&1 || { echo "RESTORE-INCOMPLETE: call() missing (send lamp/call.sh first)"; exit 9; }
aside() { sudo -n mkdir -p $U/aside && sudo -n mv -n "$1" "$U/aside/$(basename "$1").$(date +%s)"; }
if sudo -n grep -q voice-zone-bound $U/undo.txt 2>/dev/null; then
  aside /run/systemd/system/pai-voice.service.d/zzzz-eval-zone.conf
  sudo -n systemctl daemon-reload; sudo -n systemctl restart pai-voice; sleep 8
  echo "zone bind moved aside; pai-voice $(systemctl is-active pai-voice)"
fi
# Only the timer identities recorded by this kit are candidates for cleanup.
receipt restore || { echo "RESTORE-INCOMPLETE: timer receipts require inspection"; exit 9; }
sudo -n test -f $U/undo.txt && aside $U/undo.txt
# Check, don't trust: no eval drop-in left.
echo "pai-voice drop-ins: $(ls /run/systemd/system/pai-voice.service.d 2>/dev/null | tr '\n' ' ')"
echo "pai-name drop-ins: $(ls /run/systemd/system/pai-name.service.d 2>/dev/null | tr '\n' ' ')"
ls /run/systemd/system/pai-voice.service.d 2>/dev/null | grep -q zzzz-eval-zone && echo "RESTORE-INCOMPLETE: the zone bind is still there"
echo "RESTORE-DONE $(date +%T)"
