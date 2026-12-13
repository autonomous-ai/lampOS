#!/bin/sh
# Dispatch one retained creation key as a bounded service owned by systemd.
set -eu
export LC_ALL=C
incomplete() { echo 'TIMER-DISPATCH-INCOMPLETE' >&2; exit 3; }
[ "$#" = 6 ] || incomplete
wrapper=$1
wrapper_sha=$2
binary=$3
binary_sha=$4
generation=$5
key=$6
[ "${#wrapper_sha}" = 64 ] && [ "${#binary_sha}" = 64 ] || incomplete
[ "${#generation}" = 32 ] && [ "${#key}" = 32 ] || incomplete
case "$wrapper_sha$binary_sha$generation$key" in *[!0-9a-f]*) incomplete;; esac
# Keep manager argument expansion inert; the child checks binary ownership/hash.
case "$binary" in /*) ;; *) incomplete;; esac
case "$binary/" in *[!a-zA-Z0-9_./-]*|*//*|*/./*|*/../*) incomplete;; esac
# The frozen wrapper is checked before the manager executes it. The wrapper
# checks the separately pinned binary inside the service before any creation.
case "$wrapper" in /*) ;; *) incomplete;; esac
# Staged artifacts use canonical ASCII paths. Check every component before
# hashing; ownership by root and no group/other writes keeps that path stable
# against other users until execution. Concurrent root changes are out of scope.
case "$wrapper/" in *[!a-zA-Z0-9_./-]*|*//*|*/./*|*/../*) incomplete;; esac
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
remaining=${wrapper#/}
path=
while [ -n "$remaining" ]; do
  component=${remaining%%/*}
  if [ "$remaining" = "$component" ]; then remaining=; else remaining=${remaining#*/}; fi
  path=$path/$component
  [ ! -L "$path" ] || incomplete
  [ -z "$remaining" ] || [ -d "$path" ] || incomplete
  trusted_metadata "$path"
done
[ -f "$wrapper" ] && [ -x "$wrapper" ] && [ "$links" = 1 ] || incomplete
actual=$(/usr/bin/sha256sum < "$wrapper") || incomplete
[ "${actual%% *}" = "$wrapper_sha" ] || incomplete
# No scope, terminal, session child or automatic retry. A lost client/output
# leaves the durable ledger for restoration; it never proves creation failed.
result=$(/usr/bin/timeout --signal=KILL 70s /usr/bin/systemd-run \
  --quiet --no-ask-password --wait --pipe --collect --service-type=exec \
  --unit="ee9784-timer-$generation-$key" \
  --property=User=root --property=RuntimeMaxSec=60s \
  --property=TimeoutStopSec=5s --property=KillMode=control-group \
  --property=Restart=no --property=UMask=0077 \
  /usr/bin/timeout --signal=KILL 40s /bin/sh "$wrapper" \
  create "$binary" "$binary_sha" "$generation" "$key" </dev/null 2>/dev/null) || incomplete
[ "${#result}" -le 180 ] || incomplete
case "$result" in *'
'*) incomplete;; esac
# Require the complete creation receipt and successful manager exit together.
printf '%s\n' "$result" | /usr/bin/grep -Eq '^\{"code":0,"delivery":1,"due_unix_ms":[1-9][0-9]{0,19},"id":[1-9][0-9]{0,19},"revision":[1-9][0-9]{0,19},"state":1,"version":1\}$' || incomplete
printf '%s\n' "$result" | /usr/bin/sed -E 's/.*"due_unix_ms":([0-9]+),"id":([0-9]+),"revision":([0-9]+).*/\1 \2 \3/' |
  /usr/bin/awk '{ for (i=1;i<=3;i++) if (length($i) == 20 && ("x" $i) > "x18446744073709551615") exit 1 }' || incomplete
# Bind the validated worker receipt to this dispatch's retained identifiers.
printf 'TIMER-CREATED %s %s\n%s\n' "$generation" "$key" "$result"
