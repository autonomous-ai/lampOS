#!/bin/bash
# kit-9784 state: runs ON the lamp (sent on stdin to `bash -s`), reads only. One "key value" line each, sorted, so the
# put-back is a plain diff of the lines read before the run and after it (#9784):
#   build    the installed sequence (/var/lib/lampos-update/state.json)
#   exe      every unit the eval follows: active state and the sha256 of its running binary (/proc/<MainPID>/exe)
#   run      every file under /run/systemd/system (drop-ins and runtime units) with its sha256
#   speaker  the Speaker control on cards 0 and 2 (level and on/off)
#   mute     the voice's live mute (the bus voice/mute latest, never the record file)
set -u
s() { sudo -n "$@"; }
{
  echo "build $(s grep -o -E '"sequence": *[0-9]+' /var/lib/lampos-update/state.json | head -n 1 | grep -o -E '[0-9]+$')"
  for u in lamp-voice lamp-name lamp-policy lamp-actions lamp-controls lamp-schedule; do
    p=$(systemctl show -p MainPID --value $u)
    echo "exe $u $(systemctl is-active $u) $(s sha256sum /proc/$p/exe 2>/dev/null | cut -c1-64)"
  done
  s find /run/systemd/system -type f 2>/dev/null | sort | while read -r f; do echo "run $f $(s sha256sum "$f" | cut -c1-64)"; done
  for c in 0 2; do echo "speaker card$c $(amixer -c $c sget Speaker 2>/dev/null | grep -o -E '\[[0-9]+%\]|\[(on|off)\]' | head -n 2 | tr '\n' ' ')"; done
  echo "mute $(s tail -n 1 /run/lampos-bus/voice/mute/latest 2>/dev/null | grep -o -E '"muted": *(true|false)' | tr -d ' ')"
} | sort
echo "STATE-READ"
