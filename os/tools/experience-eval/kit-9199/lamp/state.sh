#!/bin/bash
# kit-9784 state: runs ON the lamp (sent on stdin to `bash -s`), reads only. One "key value" line each, sorted, so the
# put-back is a plain diff of the lines read before the run and after it (#9784):
#   build    the installed sequence (/var/lib/lampos-update/state.json)
#   exe      every unit the eval follows: active state and the sha256 of its running binary (/proc/<MainPID>/exe)
#   run      each regular file or link under /run/systemd/system, its hash and kind
#   speaker  all Speaker channels on cards 0 and 2 (level and on/off)
#   mute     the voice's live mute: the bus voice/mute latest while fresh (at_unix_ms within 3 s, its declared life);
#            stale, the durable record's muted field (/var/lib/lampOS/voice/mute/record.json), as gate_only v2 reads it
#            (the PM 11 Dec 03:00: with LAMP_HEAD_TOUCH=off the voice never says voice/mute, so the bus keeps the last
#            voice's value for hours and a stale "muted":false would read as found); absent or malformed on the bus, or
#            no record, "muted":unknown (an absent value never falls back, as gate_only v2)
set -eu
set -o pipefail
s() { sudo -n "$@"; }
{
  echo "build $(s grep -o -E '"sequence": *[0-9]+' /var/lib/lampos-update/state.json | head -n 1 | grep -o -E '[0-9]+$')"
  for u in lamp-voice lamp-name lamp-policy lamp-actions lamp-controls lamp-schedule; do
    p=$(systemctl show -p MainPID --value $u)
    echo "exe $u $(systemctl is-active $u) $(s sha256sum /proc/$p/exe 2>/dev/null | cut -c1-64)"
  done
  s find /run/systemd/system \( -type f -o -type l \) 2>/dev/null | sort | while read -r f; do
    if s test -L "$f"; then
      target=$(s readlink "$f") || exit 1
      echo "run $f $(printf '%s\n' "$target" | sha256sum | cut -c1-64) link"
    else echo "run $f $(s sha256sum "$f" | cut -c1-64) file"; fi
  done
  for c in 0 2; do echo "speaker card$c $(amixer -c $c sget Speaker 2>/dev/null | grep -o -E '\[[0-9]+%\]|\[(on|off)\]' | tr '\n' ' ')"; done
  L=$(s cat /run/lampos-bus/voice/mute/latest 2>/dev/null); at=$(head -n 1 <<<"$L" | grep -o -E '"at_unix_ms": *[0-9]+' | grep -o -E '[0-9]+$')
  age=$(( $(date +%s%3N) - ${at:-0} ))
  if [ -n "$at" ] && [ "$age" -ge 0 ] && [ "$age" -le 3000 ]; then
    v=$(tail -n 1 <<<"$L" | grep -o -E '"muted": *(true|false)' | tr -d ' ')
  elif [ -n "$at" ] && [ "$age" -gt 3000 ]; then
    # A running voice keeps its restart guard in the record (lamp-voice hand_controls.rs, arm_guard_at): muted true
    # with record.json.restart-guard naming its clock_id and through_us is the guard of an open voice, not a mute (the
    # PM 11 Dec 04:05); no marker, or another, a chosen mute.
    v=$(s python3 -c 'import json,sys
r=json.load(open(sys.argv[1])); m=r.get("muted")
if m is True:
    try:
        g=open(sys.argv[1]+".restart-guard").read().split("\n")
        if g[2:]==[""] and g[0] and g[0]==r.get("clock_id") and g[1].isdigit() and int(g[1])==r.get("through_us"): m=False
    except (OSError,IndexError): pass
print({True:"\"muted\":true",False:"\"muted\":false"}.get(m,""))' /var/lib/lampOS/voice/mute/record.json 2>/dev/null)
  fi
  echo "mute ${v:-\"muted\":unknown}"
} | sort
echo "STATE-READ"
