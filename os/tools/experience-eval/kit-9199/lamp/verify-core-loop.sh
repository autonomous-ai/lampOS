#!/bin/bash
# Fixed outputs only. No environment values or journal contents are printed.
set -eu
arm=${1:?baseline or new}
case "$arm" in baseline|new) ;; *) exit 2;; esac
for u in pai-voice pai-policy pai-skills pai-name; do
  systemctl is-active --quiet "$u" || { echo unit_not_active; exit 1; }
  path=$(systemctl show "$u" -p ExecStart --value)
  dropins=$(systemctl show "$u" -p DropInPaths --value)
  if [ "$arm" = baseline ] || [ "$u" = pai-name ]; then
    case "$path" in *"path=/opt/pai/"*) ;; *) echo not_installed_program; exit 1;; esac
    case "$path" in *"/var/lib/pai-core-loop-1201/"*) echo integration_still_active; exit 1;; esac
    case "$dropins" in *"/run/"*) echo runtime_override_present; exit 1;; esac
  else
    part=${u#pai-}
    case "$path" in *"path=/var/lib/pai-core-loop-1201/$part/$u "*) ;; *) echo integration_not_active; exit 1;; esac
    for dropin in $dropins; do
      case "$dropin" in /run/*)
        [ "$dropin" = "/run/systemd/system/$u.service.d/zzz-core-loop.conf" ] || { echo extra_runtime_override; exit 1; };;
      esac
    done
  fi
done
if [ "$arm" = new ]; then
  systemctl is-active --quiet pai-world || { echo world_not_active; exit 1; }
  for key in PAI_HEARD_CALL_TAKES_NEXT_LINE PAI_REMINDER_WAITS_FOR_POLICY PAI_VOICE_WORLD_CONTEXT PAI_VOICE_ASK_POLICY PAI_VOICE_GOALS; do
    systemctl show pai-voice -p Environment --value | tr ' ' '\n' | grep -qx "$key=on" || { echo voice_switch_missing; exit 1; }
  done
  for u in pai-policy pai-skills; do
    systemctl show "$u" -p Environment --value | tr ' ' '\n' | grep -qx 'PAI_REMINDER_WAITS_FOR_POLICY=on' || { echo reminder_switch_missing; exit 1; }
  done
  systemctl show pai-skills -p Environment --value | tr ' ' '\n' | grep -qx 'PAI_SKILLS_ASK=policy' || { echo skills_switch_missing; exit 1; }
fi
echo arm_verified
