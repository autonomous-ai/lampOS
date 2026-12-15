#!/bin/sh
# Read a pinned staged collector synchronously; output is evidence, not a release receipt.
set -eu
incomplete() { echo 'VOICE-INPUT-INCOMPLETE' >&2; exit 3; }
[ "$#" = 2 ] || incomplete
binary=$1
expected=$2
case "$binary" in /*) ;; *) incomplete;; esac
[ -f "$binary" ] && [ ! -L "$binary" ] && [ -x "$binary" ] || incomplete
[ "${#expected}" = 64 ] || incomplete
case "$expected" in *[!0-9a-f]*) incomplete;; esac
actual=$(/usr/bin/sha256sum < "$binary") || incomplete
[ "${actual%% *}" = "$expected" ] || incomplete
result=$(/usr/bin/timeout --signal=KILL 6s "$binary" 2>/dev/null) || incomplete
# The reviewed collector writes one fixed numeric JSON object. A caller consumes
# it together with this command's exit status, immediately after restoration.
case "$result" in *'
'*) incomplete;; esac
printf '%s\n' "$result" | /usr/bin/grep -Eq '^\{"version":1,"ready":1,"code":0,"age_us":(0|[1-9][0-9]{0,5}),"span_us":(0|[1-9][0-9]{0,6})\}$' || incomplete
age=$(printf '%s\n' "$result" | /usr/bin/sed -E 's/.*"age_us":([0-9]+).*/\1/')
span=$(printf '%s\n' "$result" | /usr/bin/sed -E 's/.*"span_us":([0-9]+).*/\1/')
[ "$age" -lt 500000 ] && [ "$span" -le 2000000 ] || incomplete
printf '%s\n' "$result"
