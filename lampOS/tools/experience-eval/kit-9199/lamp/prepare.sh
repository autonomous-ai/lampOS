#!/bin/bash
# Runs ON lamp-dbda (first builder's experience eval, 30 Nov 2026). Prepares a played run and records how to undo it.
#   prepare.sh installed-wake   pause the heylamp-4 trial drop-in so lamp-name runs the installed model
#   prepare.sh day-zone         bind a daytime zone over lamp-voice's /etc/localtime (quiet hours must not stop a test:
#                               the lead's 15 Nov ruling), so a scene's reminder is spoken at night
# Every change is recorded in /run/lampos-eval/undo.txt for restore.sh. Never reboots, never touches journald.
set -u
U=/run/lampos-eval; sudo -n mkdir -p $U; sudo -n chmod 700 $U
note() { echo "$1" | sudo -n tee -a $U/undo.txt >/dev/null; }
for what in "$@"; do
  case "$what" in
    installed-wake)
      F=/run/systemd/system/lamp-name.service.d/zz-trial-heylamp4.conf
      if [ -f "$F" ]; then
        sudo -n mv "$F" $U/zz-trial-heylamp4.conf.saved && note "wake-trial-saved"
        sudo -n systemctl daemon-reload; sudo -n systemctl restart lamp-name; sleep 6
      fi
      echo "lamp-name now: $(sudo -n journalctl -u lamp-name -n 30 --no-pager -o cat | grep 'lamp-name: started' | tail -n 1 | grep -o -E 'models=[^ ]+')"
      ;;
    day-zone)
      D=/run/systemd/system/lamp-voice.service.d; sudo -n mkdir -p $D
      printf '[Service]\nBindReadOnlyPaths=/usr/share/zoneinfo/America/New_York:/etc/localtime\n' | sudo -n tee $D/zzzz-eval-zone.conf >/dev/null
      note "voice-zone-bound"
      sudo -n systemctl daemon-reload; sudo -n systemctl restart lamp-voice; sleep 10
      echo "lamp-voice: $(systemctl is-active lamp-voice), zone bound for the run (America/New_York)"
      ;;
  esac
done
