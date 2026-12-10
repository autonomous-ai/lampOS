#!/bin/bash
# Keeps a lamp's journal for the experience units on this Mac, because a lamp's own journal is small and drops
# hours (lamp-dbda, 30 Nov: nothing kept for 17:45-18:00). Counts and times only: these units log word counts, not words.
# LAMP=lamp-xxxx picks the lamp from the team's lamp table (lamphost.sh).
# Appends to realuse/journal-YYYYMMDD.log; reconnects on any drop. Stop: kill "$(cat realuse/collect.pid)".
cd "$(dirname "$0")" || exit 1
. ./lamphost.sh; lamp_from_table || exit 2
mkdir -p realuse; echo $$ > realuse/collect.pid
SSH=(ssh -o BatchMode=yes -o ConnectTimeout=10 -o ServerAliveInterval=15 -o ControlPath=none ${LAMP_SSH_OPTS:-} "$LAMP_SSH_TARGET")
while true; do
  "${SSH[@]}" "sudo -n journalctl -f -n 0 -o short-unix -u lamp-voice -u lamp-name -u lamp-policy -u lamp-actions -u lamp-controls" 2>/dev/null |
    while IFS= read -r line; do printf '%s\n' "$line" >> "realuse/journal-$(date +%Y%m%d).log"; done
  sleep 10
done
