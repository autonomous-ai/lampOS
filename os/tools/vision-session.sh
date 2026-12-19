#!/usr/bin/env bash
# An identity recording session on this lamp (docs/vision-eval.md, "Running a
# session on a lamp"; scholes-P1). Run it on the lamp, as root:
#
#   os/tools/vision-session.sh start /opt/pai/eyes/<sha256>/pai-eyes
#   os/tools/vision-session.sh status
#   os/tools/vision-session.sh stop
#
# start points pai-eyes.service at a test build with a drop-in that keeps the
# unit's own command line and environment and changes four things: --record on
# is added; --people becomes the session's own
# (/var/lib/pai-eyes/eval-people.json), so a participant never enters the
# lamp's people; the eyes' who service on the bus is the session's
# (PAI_EYES_WHO_SERVICE=eyes/eval_who, and no eyes/known), so no part asking
# the lamp's eyes who is known, the voice included (#10152), is told a
# participant's name; an older unit's --who-socket is given its own path
# (/run/pai-eyes/eval-who.sock), which these eyes take and ignore (the product's
# unit passes none); --known-file,
# which units from before the known ask still pass, is left out. It restarts the eyes and waits for the
# journal to say they are recording. stop removes the drop-in and restarts the
# eyes on the product's build. status says which is running and the newest
# recording's counts. The recordings themselves are copied off and deleted from
# the Mac (vision-eval.md, step 5).
#
# SYSTEMCTL, JOURNALCTL and DROPIN_DIR name stand-ins for a test
# (vision-session-test.sh).
set -euo pipefail

SYSTEMCTL=${SYSTEMCTL:-systemctl}
JOURNALCTL=${JOURNALCTL:-journalctl}
DROPIN_DIR=${DROPIN_DIR:-/etc/systemd/system/pai-eyes.service.d}
DROPIN=$DROPIN_DIR/zz-vision-record.conf
RECORDS=${RECORDS:-/var/lib/pai-eyes/record}
EVAL_PEOPLE=${EVAL_PEOPLE:-/var/lib/pai-eyes/eval-people.json}
EVAL_WHO=/run/pai-eyes/eval-who.sock
EVAL_WHO_SERVICE=eyes/eval_who

# The unit's own command line: its last non-empty ExecStart=.
unit_command() {
  $SYSTEMCTL cat pai-eyes.service | sed -n 's/^ExecStart=\(..*\)$/\1/p' | tail -n 1
}

# The session's command line, made from the unit's on stdin and the test build.
session_command() { # session_command BINARY
  local binary=$1 line
  read -r line
  # shellcheck disable=SC2001 # one substitution per option, kept readable
  line=$(echo "$line" | sed -E \
    -e "s#^[^ ]+#$binary#" \
    -e "s#--people [^ ]+#--people $EVAL_PEOPLE#" \
    -e "s#--who-socket [^ ]+#--who-socket $EVAL_WHO#" \
    -e 's#[ ]--known-file [^ ]+##')
  case " $line " in
    *" --people $EVAL_PEOPLE "*) ;;
    *) echo "the unit has no --people: nobody can be recognised" >&2; return 2 ;;
  esac
  echo "$line --record on"
}

case ${1:-} in
  start)
    binary=${2:?start needs the test build of pai-eyes}
    [[ -x $binary ]] || { echo "$binary is not an executable" >&2; exit 2; }
    [[ ! -e $DROPIN ]] || { echo "a session is set up already: stop it first" >&2; exit 2; }
    command=$(unit_command | session_command "$binary")
    mkdir -p "$DROPIN_DIR"
    printf '[Service]\nExecStart=\nExecStart=%s\nEnvironment=PAI_EYES_WHO_SERVICE=%s\n' "$command" "$EVAL_WHO_SERVICE" >"$DROPIN"
    $SYSTEMCTL daemon-reload
    since=$(date '+%Y-%m-%d %H:%M:%S')
    $SYSTEMCTL restart pai-eyes.service
    for _ in $(seq 1 20); do
      if $JOURNALCTL -u pai-eyes.service --since "$since" --no-pager -q | grep -q 'pai-eyes: recording each look in'; then
        $JOURNALCTL -u pai-eyes.service --since "$since" --no-pager -q | grep 'recording each look in' | tail -n 1
        exit 0
      fi
      sleep 0.5
    done
    echo "the eyes did not say they are recording: see journalctl -u pai-eyes" >&2
    exit 1
    ;;
  stop)
    rm -f "$DROPIN"
    $SYSTEMCTL daemon-reload
    $SYSTEMCTL restart pai-eyes.service
    echo "the product's eyes: $($SYSTEMCTL is-active pai-eyes.service)"
    # What stays on the lamp after a session is people's faces: say so.
    kept=$(find "$RECORDS" -mindepth 1 -maxdepth 1 -type d 2>/dev/null | wc -l | tr -d " ")
    if [[ $kept -gt 0 ]]; then
      echo "warning: $kept recording(s) of people's faces are still on this lamp, in $RECORDS: copy them off and delete them here (vision-eval.md, step 5)" >&2
    fi
    if [[ -e $EVAL_PEOPLE ]]; then
      echo "warning: the session's face prints are still on this lamp, in $EVAL_PEOPLE: delete it when the evaluation ends" >&2
    fi
    ;;
  status)
    if [[ -e $DROPIN ]]; then echo "session: set up ($DROPIN)"; else echo "session: none, the product's eyes"; fi
    newest=$(find "$RECORDS" -mindepth 1 -maxdepth 1 -type d -exec basename {} \; 2>/dev/null | sort -n | tail -n 1 || true)
    if [[ -n $newest ]]; then
      frames=$(find "$RECORDS/$newest/frames" -type f | wc -l | tr -d " ")
      looks=$(wc -l <"$RECORDS/$newest/looks.jsonl" | tr -d " ")
      timeline=$([[ -f $RECORDS/$newest/timeline.jsonl ]] && wc -l <"$RECORDS/$newest/timeline.jsonl" | tr -d " " || echo 0)
      echo "newest recording: $RECORDS/$newest: $frames frames, $looks looks, $timeline timeline lines"
    else
      echo "no recording"
    fi
    ;;
  *)
    sed -n '2,20p' "$0" >&2
    exit 2
    ;;
esac
