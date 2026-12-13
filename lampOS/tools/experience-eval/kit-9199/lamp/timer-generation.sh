#!/bin/sh
# Run one pinned timer-generation operation and validate its numeric receipt.
set -eu
export LC_ALL=C
incomplete() { echo 'TIMER-RESTORE-INCOMPLETE' >&2; exit 3; }
[ "$#" -ge 4 ] || incomplete
operation=$1
case "$operation" in
  prepare-shared|restore-shared) [ "$#" = 4 ] || incomplete;;
  create)
    [ "$#" = 5 ] || incomplete
    key=$5
    [ "${#key}" = 32 ] || incomplete
    case "$key" in *[!0-9a-f]*) incomplete;; esac;;
  *) incomplete;;
esac
binary=$2
expected=$3
generation=$4
case "$binary" in /*) ;; *) incomplete;; esac
# Staged artifacts use canonical ASCII paths. Check every component before
# hashing; ownership by root and no group/other writes keeps that path stable
# against other users until execution. Concurrent root changes are out of scope.
case "$binary/" in *[!a-zA-Z0-9_./-]*|*//*|*/./*|*/../*) incomplete;; esac
trusted_metadata() {
  metadata=$(/usr/bin/stat -c '%u:%a:%h' -- "$1" 2>/dev/null) || incomplete
  case "$metadata" in *'
'*) incomplete;; esac
  printf '%s\n' "$metadata" | /usr/bin/grep -Eq '^0:[0-7]{1,4}:[1-9][0-9]*$' || incomplete
  permissions=${metadata#*:}; permissions=${permissions%%:*}
  [ "$((0$permissions & 0022))" = 0 ] || incomplete
  links=${metadata##*:}
}
trusted_metadata /
remaining=${binary#/}
path=
while [ -n "$remaining" ]; do
  component=${remaining%%/*}
  if [ "$remaining" = "$component" ]; then remaining=; else remaining=${remaining#*/}; fi
  path=$path/$component
  [ ! -L "$path" ] || incomplete
  [ -z "$remaining" ] || [ -d "$path" ] || incomplete
  trusted_metadata "$path"
done
[ -f "$binary" ] && [ -x "$binary" ] && [ "$links" = 1 ] || incomplete
[ "${#expected}" = 64 ] && [ "${#generation}" = 32 ] || incomplete
case "$expected$generation" in *[!0-9a-f]*) incomplete;; esac
actual=$(/usr/bin/sha256sum < "$binary") || incomplete
[ "${actual%% *}" = "$expected" ] || incomplete
# Shared modes inherit stdin unchanged; the caller retains its descriptor.
# Creation is run by the manager with null stdin and takes its own lock in Rust.
# Every caller imposes a 40-second bound on this entire wrapper.
if [ "$operation" = create ]; then
  result=$(/usr/bin/timeout --signal=KILL 35s "$binary" create "$generation" "$key" 2>/dev/null) || incomplete
else
  result=$(/usr/bin/timeout --signal=KILL 35s "$binary" "$operation" "$generation" 2>/dev/null) || incomplete
fi
[ "${#result}" -le 180 ] || incomplete
case "$result" in *'
'*) incomplete;; esac
# A creation receipt identifies the durable owned timer, never a ready/closed stage.
if [ "$operation" = create ]; then
  printf '%s\n' "$result" | /usr/bin/grep -Eq '^\{"code":0,"delivery":1,"due_unix_ms":[1-9][0-9]{0,19},"id":[1-9][0-9]{0,19},"revision":[1-9][0-9]{0,19},"state":1,"version":1\}$' || incomplete
  printf '%s\n' "$result" | /usr/bin/sed -E 's/.*"due_unix_ms":([0-9]+),"id":([0-9]+),"revision":([0-9]+).*/\1 \2 \3/' |
    /usr/bin/awk '{ for (i=1;i<=3;i++) if (length($i) == 20 && ("x" $i) > "x18446744073709551615") exit 1 }' || incomplete
  printf '%s\n' "$result"
  exit 0
fi
# Preparation has a distinct state and no observed Schedule revision.
if [ "$operation" = prepare-shared ]; then
  [ "$result" = '{"code":0,"delivery":0,"due_unix_ms":0,"id":0,"revision":0,"state":3,"version":1}' ] || incomplete
  printf '%s\n' "$result"
  exit 0
fi
# The pinned serde_json Value serializer sorts the fixed numeric fields.
printf '%s\n' "$result" | /usr/bin/grep -Eq '^\{"code":0,"delivery":0,"due_unix_ms":0,"id":0,"revision":(0|[1-9][0-9]{0,19}),"state":2,"version":1\}$' || incomplete
revision=$(printf '%s\n' "$result" | /usr/bin/sed -E 's/.*"revision":([0-9]+).*/\1/')
printf '%s\n' "$revision" | /usr/bin/awk '{ if (length($0) == 20 && ("x" $0) > "x18446744073709551615") exit 1 }' || incomplete
printf '%s\n' "$result"
