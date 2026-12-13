#!/bin/bash
# Runs ON the lamp (first builder's experience eval, 30 Nov 2026; any team lamp since #9784). Prepares a played run
# and records how to undo it.
#   prepare.sh day-zone         bind a daytime zone over lamp-voice's /etc/localtime (quiet hours must not stop a test:
#                               the lead's 15 Nov ruling), so a scene's reminder is spoken at night
# Every change is recorded in /run/lampos-eval/undo.txt for restore.sh. Never reboots, never touches journald.
# (The lamp-dbda-only `installed-wake`, which paused its heylamp-4 trial drop-in, was dropped in #9784.)
set -u
U=/run/lampos-eval; sudo -n mkdir -p $U; sudo -n chmod 700 $U
note() { echo "$1" | sudo -n tee -a $U/undo.txt >/dev/null; }
for what in "$@"; do
  case "$what" in
    day-zone)
      D=/run/systemd/system/lamp-voice.service.d; sudo -n mkdir -p $D
      printf '[Service]\nBindReadOnlyPaths=/usr/share/zoneinfo/America/New_York:/etc/localtime\n' | sudo -n tee $D/zzzz-eval-zone.conf >/dev/null
      note "voice-zone-bound"
      sudo -n systemctl daemon-reload; sudo -n systemctl restart lamp-voice; sleep 10
      echo "lamp-voice: $(systemctl is-active lamp-voice), zone bound for the run (America/New_York)"
      ;;
    *) echo "PREPARE-REFUSED: unknown step $what"; exit 2 ;;
  esac
done
