#!/bin/bash
# Keeps lamp-dbda's journal for the experience units on this Mac, because the lamp's own journal is small and drops
# hours (30 Nov: nothing kept for 17:45-18:00). Counts and times only: these units log word counts, not words.
# Appends to realuse/journal-YYYYMMDD.log; reconnects on any drop. Stop: kill "$(cat realuse/collect.pid)".
cd "$(dirname "$0")"
echo $$ > realuse/collect.pid
SSH=(ssh -i ~/.ssh/lamp_4ace_voice -o IdentitiesOnly=yes -o BatchMode=yes -o ControlPath=none -o StrictHostKeyChecking=yes
     -o UserKnownHostsFile=$HOME/.ssh/lamp_dbda_known_hosts -o ConnectTimeout=8 -o ServerAliveInterval=15 orangepi@"${LAMP_HOST:?the address of the lamp is not kept in the repo}")
while true; do
  "${SSH[@]}" "sudo -n journalctl -f -n 0 -o short-unix -u lamp-voice -u lamp-name -u lamp-policy -u lamp-actions -u lamp-controls" 2>/dev/null |
    while IFS= read -r line; do printf '%s\n' "$line" >> "realuse/journal-$(date +%Y%m%d).log"; done
  sleep 10
done
