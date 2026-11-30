#!/bin/bash
# The mock lamp: setup.sh <scenario folder> <state folder>. A fake root with Hermes installed at the pin, its gateway
# active, OpenClaw's down, the record installed, and a lamp-update holding the cutover's text; the units' states as
# files; tick 0. tick.sh lays each next row of the scenario's states.tsv on it.
set -eu
SC=$1 MS=$2 PIN=d923a5eb487a17c0a68801bba9ef0f56c81040a8; R=$MS/root
mkdir -p "$R/var/lib/lampos-hermes/.hermes/hermes-agent/.git" "$R/var/lib/lampos-hermes/.local/bin" "$R/var/lib/lampos-update" \
  "$R/run/lampos-tasks" "$R/opt/lampOS/update/current" "$R/proc/4242" "$R/usr/local/bin" "$MS/units"
echo "$PIN" > "$R/var/lib/lampos-hermes/.hermes/hermes-agent/.git/HEAD"
: > "$R/var/lib/lampos-hermes/.local/bin/hermes"; : > "$R/usr/local/bin/harness"
printf '{"install":"installed","revision":3,"at_unix_ms":1,"version":"0.22.2","commit":"%s"}' "$PIN" > "$R/var/lib/lampos-update/hermes-install.json"
printf '{"install":"installed","revision":2,"at_unix_ms":1}' > "$R/var/lib/lampos-update/openclaw-install.json"
printf '{"ok":true,"default":"hermes"}\n' > "$R/run/lampos-tasks/app.sock"
for b in "$R/opt/lampOS/update/current/lamp-update" "$R/proc/4242/exe"; do
  printf 'ELF...lamp-update: \0 staged in \0 and verified: \0 stopped for the swap: \0...' > "$b"; done
printf 'MemTotal: 4000000 kB\nMemAvailable: 2500000 kB\n' > "$R/proc/meminfo"
echo active > "$MS/units/lamp-hermes-gateway.service"; echo inactive > "$MS/units/lamp-openclaw-gateway.service"
echo inactive > "$MS/units/lamp-update-harness.service"; echo active > "$MS/units/lamp-update.service"; echo active > "$MS/units/lamp-tasks.service"
echo 200 > "$MS/health"; echo 0 > "$MS/tick"; echo "$SC" > "$MS/scenario"; echo "$PIN" > "$MS/pin"
