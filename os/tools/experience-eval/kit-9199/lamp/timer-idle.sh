#!/bin/sh
# Observe this generation's manager jobs and cgroups without signalling them.
# Caller bounds the complete read to eight seconds plus one-second kill grace.
set -eu
export LC_ALL=C
incomplete() { echo 'TIMER-JOBS-INCOMPLETE' >&2; exit 3; }
[ "$#" -ge 1 ] && [ "$#" -le 17 ] && [ "${#1}" = 32 ] || incomplete
generation=$1
shift
case "$generation" in *[!0-9a-f]*) incomplete;; esac
prefix=ee9784-timer-$generation-
units=$(/usr/bin/systemctl list-units --all --plain --full --no-legend --type=service "$prefix*.service") || incomplete
names=$(printf '%s\n' "$units" | /usr/bin/awk 'NF { print $1 }')
count=0
for unit in $names; do
  count=$((count + 1)); [ "$count" -le 64 ] || incomplete
  key=${unit#"$prefix"}; key=${key%.service}
  [ "${#key}" = 32 ] && [ "$unit" = "$prefix$key.service" ] || incomplete
  case "$key" in *[!0-9a-f]*) incomplete;; esac
  properties=$(/usr/bin/systemctl show "$unit" -p ActiveState -p MainPID -p Job -p ControlGroup) || incomplete
  group=$(printf '%s\n' "$properties" | /usr/bin/awk -F= '
    NF!=2 || seen[$1]++ { exit 1 }
    $1=="ActiveState" { if ($2!="inactive" && $2!="failed") exit 1; next }
    $1=="MainPID" { if ($2!="0") exit 1; next }
    $1=="Job" { if ($2!="" && $2!="0") exit 1; next }
    $1=="ControlGroup" { group=$2; next }
    { exit 1 }
    END { if (!seen["ActiveState"] || !seen["MainPID"] || !seen["Job"] || !seen["ControlGroup"]) exit 1; print group }
  ') || incomplete
  if [ -n "$group" ]; then
    [ "$group" = "/system.slice/$unit" ] || incomplete
    directory=/sys/fs/cgroup$group
    [ ! -L "$directory" ] || incomplete
    if [ -e "$directory" ]; then
      [ -d "$directory" ] && [ -f "$directory/cgroup.events" ] || incomplete
      /usr/bin/awk '$1=="populated" { if (NF!=2 || $2!="0" || seen++) exit 1 } END { if (seen!=1) exit 1 }' "$directory/cgroup.events" || incomplete
    fi
  fi
done
# A queued start is incomplete even when list-units did not show a running unit.
jobs=$(/usr/bin/systemctl list-jobs --plain --full --no-legend) || incomplete
printf '%s\n' "$jobs" | /usr/bin/awk -v prefix="$prefix" 'index($2,prefix)==1 { exit 1 }' || incomplete
for unit in "$@"; do
  # Both current units and the pinned legacy comparison arms are queried.
  case "$unit" in pai-?*|lamp-?*) ;; *) incomplete;; esac
  case "$unit" in *[!a-z-]*) incomplete;; esac
  job=$(/usr/bin/systemctl show "$unit" -p Job --value) || incomplete
  case "$job" in ''|0) ;; *) incomplete;; esac
done
printf '%s\n' '{"version":1,"timer_jobs_idle":1}'
