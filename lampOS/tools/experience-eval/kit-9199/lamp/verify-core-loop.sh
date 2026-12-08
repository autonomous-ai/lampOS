#!/bin/bash
# Fixed outputs only. No environment values or journal contents are printed.
set -eu
arm=${1:?baseline or new}
case "$arm" in baseline|new) ;; *) exit 2;; esac
for u in lamp-voice lamp-policy lamp-skills lamp-name; do
  systemctl is-active --quiet "$u" || { echo unit_not_active; exit 1; }
  path=$(systemctl show "$u" -p ExecStart --value)
  dropins=$(systemctl show "$u" -p DropInPaths --value)
  if [ "$arm" = baseline ] || [ "$u" = lamp-name ]; then
    case "$path" in *"path=/opt/lampOS/"*) ;; *) echo not_installed_program; exit 1;; esac
    case "$path" in *"/var/lib/lampos-core-loop-1201/"*) echo integration_still_active; exit 1;; esac
    case "$dropins" in *"/run/"*) echo runtime_override_present; exit 1;; esac
  else
    part=${u#lamp-}
    case "$path" in *"path=/var/lib/lampos-core-loop-1201/$part/$u "*) ;; *) echo integration_not_active; exit 1;; esac
    for dropin in $dropins; do
      case "$dropin" in /run/*)
        [ "$dropin" = "/run/systemd/system/$u.service.d/zzz-core-loop.conf" ] || { echo extra_runtime_override; exit 1; };;
      esac
    done
  fi
done
if [ "$arm" = new ]; then
  systemctl is-active --quiet lamp-world || { echo world_not_active; exit 1; }
  for key in LAMP_HEARD_CALL_TAKES_NEXT_LINE LAMP_REMINDER_WAITS_FOR_POLICY LAMP_VOICE_WORLD_CONTEXT LAMP_VOICE_ASK_POLICY LAMP_VOICE_GOALS; do
    systemctl show lamp-voice -p Environment --value | tr ' ' '\n' | grep -qx "$key=on" || { echo voice_switch_missing; exit 1; }
  done
  for u in lamp-policy lamp-skills; do
    systemctl show "$u" -p Environment --value | tr ' ' '\n' | grep -qx 'LAMP_REMINDER_WAITS_FOR_POLICY=on' || { echo reminder_switch_missing; exit 1; }
  done
  systemctl show lamp-skills -p Environment --value | tr ' ' '\n' | grep -qx 'LAMP_SKILLS_ASK=policy' || { echo skills_switch_missing; exit 1; }
fi
echo arm_verified
