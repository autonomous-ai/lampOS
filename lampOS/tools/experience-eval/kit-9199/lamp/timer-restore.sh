#!/bin/sh
# Restore one retained timer generation through the caller's standard-input lock.
set -eu
export LC_ALL=C
incomplete() { echo 'TIMER-RESTORE-INCOMPLETE' >&2; exit 3; }
[ "$#" = 3 ] || incomplete
binary=$1
expected=$2
generation=$3
case "$binary" in /*) ;; *) incomplete;; esac
[ -f "$binary" ] && [ ! -L "$binary" ] && [ -x "$binary" ] || incomplete
[ "${#expected}" = 64 ] && [ "${#generation}" = 32 ] || incomplete
case "$expected$generation" in *[!0-9a-f]*) incomplete;; esac
actual=$(/usr/bin/sha256sum < "$binary") || incomplete
[ "${actual%% *}" = "$expected" ] || incomplete
# stdin is inherited unchanged by timeout and restore-shared. The caller keeps
# its own descriptor and imposes a 40-second bound on this entire wrapper.
result=$(/usr/bin/timeout --signal=KILL 35s "$binary" restore-shared "$generation" 2>/dev/null) || incomplete
[ "${#result}" -le 180 ] || incomplete
case "$result" in *'
'*) incomplete;; esac
# The pinned serde_json Value serializer sorts the fixed numeric fields.
printf '%s\n' "$result" | /usr/bin/grep -Eq '^\{"code":0,"delivery":0,"due_unix_ms":0,"id":0,"revision":(0|[1-9][0-9]{0,19}),"state":2,"version":1\}$' || incomplete
revision=$(printf '%s\n' "$result" | /usr/bin/sed -E 's/.*"revision":([0-9]+).*/\1/')
printf '%s\n' "$revision" | /usr/bin/awk '{ if (length($0) == 20 && ("x" $0) > "x18446744073709551615") exit 1 }' || incomplete
printf '%s\n' "$result"
