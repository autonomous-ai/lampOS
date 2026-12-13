#!/bin/sh
# Stage sealed recovery components and prepare one generation. Caller holds stdin's
# recovery lock and bounds this entire command to 60 seconds. No units are changed.
set -eu
export LC_ALL=C
umask 077
incomplete() { echo 'RECOVERY-STAGE-INCOMPLETE' >&2; exit 3; }
[ "$#" = 2 ] || incomplete
source=$1
generation=$2
stage=/var/lib/ee9784-ab
assets=$stage/recovery-assets
[ "${#generation}" = 32 ] || incomplete
case "$generation" in *[!0-9a-f]*) incomplete;; esac
trusted() {
  case "$1" in /*) ;; *) incomplete;; esac
  case "$1/" in *[!a-zA-Z0-9_./-]*|*//*|*/./*|*/../*) incomplete;; esac
  rest=${1#/}; path=/
  while :; do
    [ ! -L "$path" ] || incomplete
    metadata=$(/usr/bin/stat -c '%u:%a:%h' -- "$path" 2>/dev/null) || incomplete
    printf '%s\n' "$metadata" | /usr/bin/grep -Eq '^0:[0-7]{1,4}:[1-9][0-9]*$' || incomplete
    case "$metadata" in *'
'*) incomplete;; esac
    mode=${metadata#*:}; mode=${mode%%:*}
    [ "$((0$mode & 0022))" = 0 ] || incomplete
    links=${metadata##*:}
    [ -n "$rest" ] || break
    [ -d "$path" ] || incomplete
    part=${rest%%/*}
    if [ "$rest" = "$part" ]; then rest=; else rest=${rest#*/}; fi
    path=${path%/}/$part
  done
}
manifest() {
  cat <<'PINS'
fc3e2024ad43d055f382fb85e9fb17b2cb7aee641b86642207876b5b52b523b0 recovery-timer
f34a933b0412929bbeea2f8a0c2d7f0824e70a7fdc567ab1845edeca04fd8991 recovery-voice
67bda2f6e2d5365bf0278f9889f2ab6060a9ea0af838700119aa78986efa83fb timer-generation.sh
2298b814b012591dc2af6a85415c7c661d2fcae328328b9bd1950af655cbe6c0 timer-dispatch.sh
fe379b395c742b809ce64555fb4185d8292a52b9688898b55236a242b52a52aa voice-ready.sh
PINS
}
check_file() {
  trusted "$1"
  [ -f "$1" ] && [ "$links" = 1 ] || incomplete
  actual=$(/usr/bin/sha256sum <"$1") || incomplete
  [ "${actual%% *}" = "$2" ] || incomplete
}
trusted "$stage"; [ -d "$stage" ] || incomplete
trusted "$source"; [ -d "$source" ] || incomplete
# Prove the inherited description before creating any staging state. Reasserting
# its flock does not unlock the parent's shared open description.
lock=/run/ee9784-ab-putback.lock
trusted "$lock"; [ -f "$lock" ] && [ "$links" = 1 ] || incomplete
[ -f /proc/self/fd/0 ] || incomplete
held=$(/usr/bin/stat -Lc '%d:%i' /proc/self/fd/0) || incomplete
expected=$(/usr/bin/stat -c '%d:%i' "$lock") || incomplete
[ "$held" = "$expected" ] || incomplete
/usr/bin/flock -n 0 || incomplete
# Check every source before creating a destination. Existing or partial generations
# and artifact directories are retained; this command never adopts or replaces one.
[ ! -e "$stage/receipts" ] && [ ! -L "$stage/receipts" ] || incomplete
manifest | while read -r pin name; do check_file "$source/$name" "$pin"; done || incomplete
mkdir -m 0700 "$assets" || incomplete
manifest >"$assets/MANIFEST"
manifest | while read -r pin name; do
  /usr/bin/install -m 0500 "$source/$name" "$assets/$name" || incomplete
  check_file "$assets/$name" "$pin"
done || incomplete
# The reviewed helper validates stdin's shared-lock identity and writes its durable
# ledger/generation before the state-3 receipt. No automatic creation follows.
result=$(/usr/bin/timeout --signal=KILL 40s /bin/sh "$assets/timer-generation.sh" \
  prepare-shared "$assets/recovery-timer" \
  fc3e2024ad43d055f382fb85e9fb17b2cb7aee641b86642207876b5b52b523b0 "$generation") || incomplete
[ "$result" = '{"code":0,"delivery":0,"due_unix_ms":0,"id":0,"revision":0,"state":3,"version":1}' ] || incomplete
printf 'RECOVERY-STAGED %s\n' "$generation"
