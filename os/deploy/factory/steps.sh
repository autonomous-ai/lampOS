#!/usr/bin/env bash
# The factory's per-lamp steps for one lamp (#1682), in install.md's order:
#   1. the body's poses: pai-body-measure at rest, then (with --write) the
#      arm stood at 30% and 100% to take where this arm stops, into
#      /etc/pai/body/lamp.env
#   2. the touch pads: on GPIO head pads, which lines this unit's pads are on
#      and which way they read (pai-controls discover-head, a person holding
#      each pad), into the pins file.
#   3. the update key's public half: /etc/lampOS/update/key.pub; optionally
#      the separate Store key: /etc/pai/skills/store-key.pub (never enables Store)
#   4. the self-test, on a lamp set up from the app (it refuses on one that is
#      not; the 5 s reset after it makes the lamp unset again for packing):
#      pai-selftest --occasion factory, the lamp first stood
#      up by its running pai-body ("listening" on its mood socket) so
#      that head_move is checked whether or not the voice is up (#2232),
#      with pai-expression stopped for the run and started again after;
#      then, passed, the lamp is paused (pai-keeper pause, keeper.md) so it
#      folds and stays at rest, taking no turn, until it is next started
# Run on the lamp, as root. Every step is dry unless --write: it reads and
# says what it would write, and nothing is written to /etc. A step that
# fails stops the rest and says which. Written, steps 1, 2 and 4 need a
# person at the lamp (a hand by the arm as it stands; a swipe, a touch, a
# press; the self-test moves the head a little and lights the ring), so each
# asks first and is refused without a console.
#
#   steps.sh --unit-id ID [--write] [--update-key FILE] [--store-key FILE] [--from N] [--to N]
#            [--device /dev/ttyACM0] [--lock-directory /run/pai-locks/motor]
#            [--body-user pai] [--pins /etc/pai/controls/controls-pins.json] [--low-stand]
#
# --low-stand is for a lamp with body v2 (docs/body.md, "The low stand"): its
# stand is the low one, offsets from this lamp's own rest, kept as measured
# once the arm was seen to reach it, and its servos are let go at rest.
#
# Ctrl-C (or SIGTERM) during a stand eases the arm back, as a stand's own end
# does, waits for the body to fold and end, and stops the steps.
#
# The binaries are the installed ones; the body needs --let-go-at-stop (#1776).
# For a test, MEASURE_BIN, BODY_BIN, MOOD_BIN, CONTROLS_BIN, SELFTEST_BIN,
# KEEPER_BIN, SYSTEMCTL, JQ, SETPRIV and ETC_ROOT (a folder standing for /) replace them;
# STAND_WAIT is the seconds a stand is given (34), HEAD_STAND_WAIT the
# seconds the running body is given to stand before the self-test (9),
# BODY_START_WAIT the seconds pai-body, started for step 4 when it is not
# running, is given to open its mood socket (30),
# QUIET_WAIT the seconds waited after pai-expression stops (61), STOP_WAIT
# the seconds a stopped body is given to fold and end (12), and
# AS_BODY_USER=1 runs the body as --body-user under ETC_ROOT too.
# HEAD_LINES_FROM=FILE, for a test on a lamp with no person (#2818), passes
# discover-head --lines-from FILE: the head lines read from FILE (the high
# lines' numbers, or none), which a script writes to touch them. Its found
# pads never reach the live pins file, here or under ETC_ROOT: they are put
# in $PINS.test-input beside it, and pai-controls is not restarted.
set -uo pipefail

# The header: the comment lines from line 2 to the first that is not one.
usage() { awk 'NR > 1 && !/^#/ { exit } NR > 1' "$0" | sed 's/^# \{0,1\}//'; }

ROOT=${ETC_ROOT:-}
MEASURE_BIN=${MEASURE_BIN:-/opt/pai/body/current/pai-body-measure}
BODY_BIN=${BODY_BIN:-/opt/pai/body/current/pai-body}
MOOD_BIN=${MOOD_BIN:-/opt/pai/body/current/pai-body-mood}
STAND_WAIT=${STAND_WAIT:-34}
HEAD_STAND_WAIT=${HEAD_STAND_WAIT:-9}
BODY_START_WAIT=${BODY_START_WAIT:-30}
QUIET_WAIT=${QUIET_WAIT:-61}
# A body told SIGTERM eases the arm back and folds, up to about 6 s; twice
# that is waited before it is called stuck.
STOP_WAIT=${STOP_WAIT:-12}
SETPRIV=${SETPRIV:-setpriv}
CONTROLS_BIN=${CONTROLS_BIN:-/opt/pai/controls/current/pai-controls}
SELFTEST_BIN=${SELFTEST_BIN:-/opt/pai/selftest/current/pai-selftest}
SYSTEMCTL=${SYSTEMCTL:-systemctl}
KEEPER_BIN=${KEEPER_BIN:-/usr/local/bin/pai-keeper}
# The reset a passed step 4 runs, as the button's (setup.md, "The reset"):
# setup's own reset-now on the lamp's plan, in a unit of its own.
SETUP_BIN=${SETUP_BIN:-/opt/pai/setup/current/pai-setup}
SYSTEMD_RUN=${SYSTEMD_RUN:-/usr/bin/systemd-run}
JQ=${JQ:-jq}
UNIT_ID='' WRITE=0 KEY='' STORE_KEY='' FROM=1 TO=4 LOW_STAND=0
DEVICE=/dev/ttyACM0 LOCKS=/run/pai-locks/motor BODY_USER=pai
PINS=$ROOT/etc/pai/controls/controls-pins.json
while [[ $# -gt 0 ]]; do
  case $1 in
    --unit-id) UNIT_ID=${2:-}; shift 2 ;;
    --write) WRITE=1; shift ;;
    --low-stand) LOW_STAND=1; shift ;;
    --update-key) KEY=${2:-}; shift 2 ;;
    --store-key)
      [[ $# -ge 2 && -n ${2:-} && ${2:-} != --* ]] || { echo "factory: --store-key needs FILE" >&2; exit 2; }
      STORE_KEY=$2; shift 2 ;;
    --from) FROM=${2:-}; shift 2 ;;
    --to) TO=${2:-}; shift 2 ;;
    --device) DEVICE=${2:-}; shift 2 ;;
    --lock-directory) LOCKS=${2:-}; shift 2 ;;
    --body-user) BODY_USER=${2:-}; shift 2 ;;
    --pins) PINS=${2:-}; shift 2 ;;
    --help) usage; exit 0 ;;
    *) echo "factory: unknown option $1" >&2; usage >&2; exit 2 ;;
  esac
done
[[ -n $UNIT_ID ]] || { echo "factory: --unit-id is required" >&2; exit 2; }
[[ $FROM =~ ^[1-4]$ ]] || { echo "factory: --from takes 1 to 4" >&2; exit 2; }
[[ $TO =~ ^[1-4]$ && $TO -ge $FROM ]] || { echo "factory: --to takes $FROM to 4" >&2; exit 2; }
# On the lamp, as root, the body and its tools run as the body's user; under
# a test's ETC_ROOT, or not as root, as is.
if [[ -z ${AS_BODY_USER:-} ]]; then
  AS_BODY_USER=$([[ -z $ROOT && $(id -u) == 0 ]] && echo 1 || echo 0)
fi

PAI_ENV=$ROOT/etc/pai/body/lamp.env
KEY_PUB=$ROOT/etc/lampOS/update/key.pub
STORE_KEY_PUB=$ROOT/etc/pai/skills/store-key.pub
STAMP=$(date -u +%Y%m%dT%H%M%SZ)
MODE=$([[ $WRITE == 1 ]] && echo write || echo dry)

say() { echo "factory: $*"; }
fail() { echo "factory: FAILED: $*" >&2; return 1; }

# A person at the lamp says yes on the console, or the step is refused.
ask() {
  local answer
  if [[ -n ${ASK_ANSWER:-} ]]; then
    answer=$ASK_ANSWER # tests only (steps-test.sh): the person's answer
  else
    [[ -t 0 ]] || { fail "$1 needs a person at the lamp and a console to answer"; return 1; }
    read -r -p "factory: $1 Ready? [y/N] " answer
  fi
  [[ $answer == y || $answer == Y ]] || { fail "not ready for: $1"; return 1; }
}

# Run as the body's user on the lamp; as is under a test's ETC_ROOT. setpriv
# execs the command, so it is the process started, and a signal sent to it
# reaches it; runuser forwards SIGTERM, then kills its child 2 s later, which
# would cut a fold short (#2541). --init-groups keeps the user's groups
# (dialout, for the servo port).
as_body() {
  if [[ $AS_BODY_USER == 1 ]]; then
    "$SETPRIV" --reuid="$BODY_USER" --regid="$(id -g "$BODY_USER")" --init-groups -- "$@"
  else
    "$@"
  fi
}

# The mood tool is NOT run through as_body: the body lets in only senders the
# kernel names (os/docs/body.md, "Who may ask"): root, or the pai user as
# one of the lamp's five parts. The body's user running the tool names no
# unit and is refused, so the stand would never happen; the factory runs the
# tool as itself (root on a lamp), which the body serves as the voice's kind
# of sender: a mood, never a whole move.
# The body run by hand for a stand, while it runs. A non-interactive shell's
# background job ignores SIGINT, so Ctrl-C reaches only this script: it
# sends the body SIGTERM, which eases the arm back (the reviewer on #1744).
# The body is then left to fold and end by itself, STOP_WAIT at most, in
# pauses the traps can cut short; killed while folding it would leave the arm
# held part-way down (#2541), so it is killed only past that, and said so.
STAND_PID=''
EASED='was eased back'
ease_back() {
  [[ -n $STAND_PID ]] || return 0
  local pid=$STAND_PID tenths=0 folded=0
  EASED='was eased back'
  kill -TERM "$pid" 2>/dev/null
  while kill -0 "$pid" 2>/dev/null && ((tenths < STOP_WAIT * 10)); do
    pause 0.1
    tenths=$((tenths + 1))
  done
  if kill -0 "$pid" 2>/dev/null; then
    echo "factory: WARNING: the body did not fold and end within $STOP_WAIT s of SIGTERM: it is killed now, and the arm may be held where it is; keep a hand on it and take the power off" >&2
    kill -KILL "$pid" 2>/dev/null
    EASED='was not eased back (see the warning above)'
    folded=1
  fi
  wait "$pid" 2>/dev/null
  STAND_PID=''
  return "$folded"
}
# A body killed while folding left the arm part-way down, torque on: nothing
# after it may run, not even a rest read (the reviewer-lead on #2597).
not_folded() {
  echo "factory: the arm did not fold in time: stopped here, the arm held; a person supports it and the lamp is let go with step 1's let-go run" >&2
  exit 1
}
trap 'ease_back; echo "factory: stopped; the arm $EASED and no step after it was run" >&2; exit 130' INT TERM
# pai-controls is stopped while the touch step reads its lines; it is
# started again however the step or the script ends.
CONTROLS_STOPPED=0
controls_back() {
  [[ $CONTROLS_STOPPED == 1 ]] || return 0
  CONTROLS_STOPPED=0
  "$SYSTEMCTL" start pai-controls || fail "could not start pai-controls again"
}
# pai-expression is stopped while the self-test moves the head (#2232); it is
# started again however the step or the script ends.
EXPRESSION_STOPPED=0
expression_back() {
  [[ $EXPRESSION_STOPPED == 1 ]] || return 0
  EXPRESSION_STOPPED=0
  "$SYSTEMCTL" start pai-expression || fail "could not start pai-expression again"
}
# pai-voice reads the privacy switch from pai-controls, and pai-ears may
# listen only on the voice's lease (privacy-switch.md): with Controls stopped
# under a listening voice, the conversation ends on an unreadable switch and
# keeps the restart guard's mute (controls.md), so the voice, and the ears
# with it, stay closed and the ring stops saying what it shows, even after a
# restart (#2818 on lamp-52e6: ears/level and light/state as old as the touch
# step's stop, and record.json.restart-guard left). So those of the two that
# run are stopped before Controls is, a stop that releases the guard and
# keeps a person's own mute, and started again once Controls is back, after
# the step, however it or the script ends; the self-test still needs a fresh
# read of each, so a dead microphone or ring still fails.
LISTENERS='' LISTENERS_READ=0
listeners_down() {
  [[ $LISTENERS_READ == 1 ]] && return 0
  LISTENERS_READ=1
  local unit
  for unit in pai-voice pai-ears; do
    [[ $("$SYSTEMCTL" is-active "$unit" 2>/dev/null) == active ]] && LISTENERS+=" $unit"
  done
  [[ -n $LISTENERS ]] || return 0
  # shellcheck disable=SC2086 # the unit names, one word each
  "$SYSTEMCTL" stop $LISTENERS || { fail "could not stop$LISTENERS before pai-controls"; return 1; }
  say "stopped$LISTENERS while pai-controls is stopped, so the voice ends cleanly, not on a lost privacy switch"
}
listeners_back() {
  LISTENERS_READ=0
  [[ -n $LISTENERS ]] || return 0
  local units=$LISTENERS
  LISTENERS=''
  # shellcheck disable=SC2086 # the unit names, one word each
  "$SYSTEMCTL" start $units || { fail "could not start$units again after pai-controls"; return 1; }
  say "started$units again, pai-controls back"
}
trap 'ease_back; controls_back; expression_back; listeners_back' EXIT
# A wait the traps can cut short: bash runs a trap only once a foreground
# command ends, and a wait ends at once.
pause() {
  sleep "$1" &
  wait $!
}

# One run of the body by hand, as the watched run on lamp-cb94 (#1717):
# pai-body on a private mood socket the voice does not know, nothing else
# that moves on its own. With a SHARE, one stand: one "listening", then
# SIGTERM eases it back and folds it. Without one, it only starts and is
# stopped. Either way --let-go-at-stop (#1776) lets the lamp go once it is
# down, so that it can be read at rest again; a lamp that did not get down
# keeps holding. The body's lines are left in STAND_LOG, and shown when it
# fails. Run in this shell, never in $( ): a subshell would not ease the arm
# back on Ctrl-C.
STAND_LOG=''
body_once() {
  local share=$1 poses=$2 dir log pid body
  dir=$(mktemp -d "${ROOT:-}/tmp/factory-stand.XXXXXX") || return 1
  [[ $AS_BODY_USER == 1 ]] && chown "$BODY_USER" "$dir"
  log=$dir/body.log
  STAND_LOG=$log
  body=("$BODY_BIN" --device "$DEVICE" --unit-id "$UNIT_ID" --lock-directory "$LOCKS"
    --mood-socket "$dir/mood.sock" --reach 150,15,1,250 --speed 120 --servo-speed 1000
    --servo-acceleration 60 --force-limit 600 --rest-glance off --look-at-name off
    --let-go-at-stop on)
  # A stand wakes a head that sagged when the lamp was let go (lamp-a63e,
  # #2396: pitch 1754 under its start window) slowly home first, as the
  # product unit's body does, within 400 counts; the let-go run moves nothing.
  # shellcheck disable=SC2206 # the poses are flags, split as the unit splits them
  if [[ -n $share ]]; then
    body+=(--wake on --stand-share "$share" --stand-seconds 6 --awake-seconds 20 --idle off $poses)
  else
    body+=(--wake off)
  fi
  [[ $AS_BODY_USER == 1 ]] &&
    body=("$SETPRIV" --reuid="$BODY_USER" --regid="$(id -g "$BODY_USER")" --init-groups -- "${body[@]}")
  # Started as itself, never through a function: "as_body ... &" would make
  # $! a subshell, and SIGTERM to it would leave the body running, arm up.
  # setpriv execs the body, so $! is the body itself, and SIGTERM reaches it
  # with nothing to kill it before it has folded (as_body says why not runuser).
  "${body[@]}" >"$log" 2>&1 &
  pid=$!
  STAND_PID=$pid
  pause 4
  if ! kill -0 "$pid" 2>/dev/null; then STAND_PID=''; cat "$log" >&2; return 1; fi
  if [[ -n $share ]]; then
    "$MOOD_BIN" --socket "$dir/mood.sock" --mood listening --level 128 \
      || { ease_back || not_folded; cat "$log" >&2; return 1; }
    pause "$STAND_WAIT"
  fi
  ease_back || not_folded
}
stand_once() { body_once "$1" "$2"; }

# The rest read: pai-body-inspect's plan, no register writes, no motion.
# Its lines are printed; its words kept in READ_SAID.
READ_SAID=''
rest_read() {
  local low=()
  [[ $LOW_STAND == 1 ]] && low=(--low-stand)
  READ_SAID=$(as_body "$MEASURE_BIN" --device "$DEVICE" --unit-id "$UNIT_ID" --lock-directory "$LOCKS" \
    --write "$1" ${low[@]+"${low[@]}"} 2>&1)
  local status=$?
  printf '%s\n' "$READ_SAID"
  return "$status"
}

# Where the arm stopped standing: the last body line at its full stand,
# "arm goals [..] positions [SHOULDER, ELBOW]". Empty if it never stood.
stood_at() {
  grep -E 'stand (0\.9[5-9]|1\.00)' | grep -oE 'arm goals \[[0-9, ]+\] positions \[[0-9]+, [0-9]+\]' \
    | tail -1 | sed -E 's/.*positions \[([0-9]+), ([0-9]+)\]/\1 \2/'
}

step_body() {
  # Stopped, not only "not active": a unit waiting on its missing lamp.env
  # restarts by itself, and would start the moment this step writes it
  # (lamp-c0a4, 19 Oct: "activating", auto-restart).
  local body_state
  body_state=$("$SYSTEMCTL" is-active pai-body 2>/dev/null)
  if [[ $body_state != inactive && $body_state != failed && $body_state != unknown ]]; then
    fail "pai-body is $body_state: stop it first (systemctl stop pai-body); the read needs the servo port to itself, and a unit that restarts by itself would start as soon as lamp.env is written"
    return 1
  fi
  if [[ $WRITE == 1 && -e $PAI_ENV ]]; then
    fail "$PAI_ENV is already there: never measured over; move it aside to measure again"
    return 1
  fi
  local read_file=${ROOT:-}/tmp/factory-lamp-env-$STAMP
  if ! rest_read "$read_file"; then
    # Any run of the body leaves the lamp held, torque on, until the power
    # goes (body.md); only a run with --let-go-at-stop lets it go.
    if [[ $READ_SAID != *"has torque on"* ]]; then
      fail "pai-body-measure refused or could not read the body (its reason is above)"
      return 1
    fi
    if [[ $WRITE != 1 ]]; then
      fail "the lamp is held, torque on (a run of the body since power-on leaves it so): a written run lets it go first, with a person at the arm"
      return 1
    fi
    ask "the lamp is held, torque on: it is let go where it lies, folded, and may sag a little; keep a hand by the arm and the head." || return 1
    say "letting the lamp go"
    # A head found outside its start window is let go only with
    # --folded-arm SHOULDER,ELBOW given alone and the arm within 20 counts
    # of it (#1682); without it, as here, the run is refused, nothing written.
    # The folded counts must come from a read the person confirmed was
    # folded, never from this run's own read of where the arm is now.
    body_once "" "" || { fail "the body would not run to let the lamp go (its lines are above)"; return 1; }
    rest_read "$read_file" || { fail "pai-body-measure still refused after the lamp was let go (its reason is above)"; return 1; }
  fi
  if [[ $WRITE != 1 ]]; then
    say "would stand the arm at 30% and 100%, with a person's hand on it, to take where it stops into --stand (dry)"
    return 0
  fi
  # The stand: lamp-4ace's until this arm's is measured (#1717's run).
  ask "the arm's stand: it rises to 30%, then to its full stand, and folds after each; keep a hand resting on the arm and say stop at any time." || return 1
  local poses stood shoulder elbow standing
  poses=$(sed -n 's/^BODY_POSES="\(.*\)"$/\1/p' "$read_file")
  [[ -n $poses ]] || { fail "the read gave no BODY_POSES"; return 1; }
  say "standing at 30%"
  stand_once 30 "$poses" || { fail "the body would not run for the 30% stand (its lines are above)"; return 1; }
  say "standing at 100%"
  stand_once 100 "$poses" || { fail "the body would not run for the 100% stand (its lines are above)"; return 1; }
  stood=$(stood_at <"$STAND_LOG")
  [[ -n $stood ]] || { tail -5 "$STAND_LOG" >&2; fail "the arm did not reach its full stand, so its stand was not measured"; return 1; }
  read -r shoulder elbow <<<"$stood"
  say "this arm stands at shoulder $shoulder, elbow $elbow"
  # The low stand is the same offsets on every lamp: an elbow on its fold
  # must not be asked for where it sagged to, under its stop.
  if [[ $LOW_STAND == 1 ]]; then
    read -r shoulder elbow <<<"$(sed -n 's/.*--stand [0-9]*,[0-9]*,[0-9]*,\([0-9]*\),\([0-9]*\).*/\1 \2/p' <<<"$poses")"
  fi
  # --stand PITCH,ROLL,YAW,SHOULDER,ELBOW: this arm's own last two.
  standing=$(sed -n 's/.*--stand \([0-9]*,[0-9]*,[0-9]*\),[0-9]*,[0-9]*.*/\1/p' <<<"$poses")
  [[ -n $standing ]] || { fail "the read gave no --stand"; return 1; }
  install -d -m 0755 "$(dirname "$PAI_ENV")" || return 1
  sed -e "s/--stand [0-9]*,[0-9]*,[0-9]*,[0-9]*,[0-9]*/--stand $standing,$shoulder,$elbow/" \
    -e "s/^# home, folded-arm: found at rest. stand: lamp-4ace's with this lamp's roll and yaw./# home, folded-arm: found at rest. stand: this arm's, stood at 100% by the factory's steps, with this lamp's roll and yaw./" \
    "$read_file" >"$PAI_ENV.new" && mv -n "$PAI_ENV.new" "$PAI_ENV" && [[ ! -e $PAI_ENV.new ]] \
    || { fail "could not write $PAI_ENV"; return 1; }
  chmod 0644 "$PAI_ENV"
  say "wrote $PAI_ENV"
  cat "$PAI_ENV"
}

# GPIO head pads differ by unit: each lamp's are on any of lines 37, 96, 97
# and 98, and the hardware team's test passes when two or more read a touch
# (the hardware lead, #2182): lamp-52e6's and lamp-cb94's on 97 and 98,
# lamp-dbda's on 37, 96 and 97. The product's pins read all four until this
# step writes the unit's own (#1798). discover-head samples the four with
# both pulls and counts complete pulses; a line driven at idle that gave two
# or more, or one long hold, is a pad, and its idle level gives its polarity.
# Two to four such lines, or nothing is written. The pull follows the
# polarity, so a line with nothing on it reads as not touched. Each unit's pads also rest and read
# differently (#1764): lamp-cb94's line 97 flipped at rest and read touched
# for 77 s, lamp-c0a4's pulsed under a hand. So the read begins with 10 s of
# hands away, a pad whose line changed then is refused, and each pad's own
# baseline is written beside it (head_rest: its rest, and whether a touch
# holds its level or pulses), which pai-controls reads it by (#711).
step_head_pads() {
  if [[ $WRITE != 1 ]]; then
    say "would stop pai-controls, run $CONTROLS_BIN discover-head --seconds 40 --rest-seconds 10 with a person's hands away for 11 s, then holding each head pad about 2 s, write the pads' lines, polarity and rest into $PINS and start pai-controls again (dry)"
    return 0
  fi
  command -v "$JQ" >/dev/null || { fail "$JQ is not installed: the head pads step reads discover-head's report with it"; return 1; }
  ask "the head pads: for 40 s, hands away from the lamp for the first 11 s (count them), then hold head pad 1 about 2 s and let go, then head pad 2 the same, and any other head pad the same; a hand on two at once is fine (the button is off meanwhile)." || return 1
  local report=$ROOT/var/tmp/factory-head-pads-$STAMP.json out=$PINS.factory-$STAMP pads
  mkdir -p "$(dirname "$report")"
  listeners_down || return 1
  "$SYSTEMCTL" stop pai-controls || { fail "could not stop pai-controls"; return 1; }
  CONTROLS_STOPPED=1
  "$CONTROLS_BIN" discover-head --seconds 40 --rest-seconds 10 ${HEAD_LINES_FROM:+--lines-from "$HEAD_LINES_FROM"} >"$report"
  local status=$?
  controls_back
  [[ $status == 0 ]] || { fail "discover-head could not read the head lines (report: $report)"; return 1; }
  say "the head pads report: $report"
  pads=$("$JQ" -c '[.lines[] | select(.active_low_candidate != null)
    | {line, active_low: .active_low_candidate, pull: (if .active_low_candidate then "up" else "down" end),
       rest_changes, reads}]' "$report") \
    || { fail "the head pads report could not be read"; return 1; }
  # Each pad as it was found, so the person hears which touches counted
  # (thirteen-P4).
  local found
  while read -r found; do
    [[ -n $found ]] && say "$found"
  done < <("$JQ" -r '.[] | "a head pad on line \(.line): rests \(if .active_low then "high" else "low" end), \(.reads // "touch not told") under a hand"' <<<"$pads")
  local restless
  restless=$("$JQ" -c '[.[] | select((.rest_changes // 0) > 0) | .line]' <<<"$pads")
  if [[ $restless != "[]" ]]; then
    fail "head pad lines $restless changed with hands away, so their rest does not hold and a touch can't be told on them (#1764): the pins are not changed (report: $report)"
    return 1
  fi
  local unread
  unread=$("$JQ" -c '[.[] | select(.rest_changes != null and .reads == null) | .line]' <<<"$pads")
  if [[ $unread != "[]" ]]; then
    fail "head pad lines $unread were neither held half a second nor pulsing under the hand: hold each pad about 2 s, and run the step again (report: $report)"
    return 1
  fi
  if (( $("$JQ" length <<<"$pads") < 2 )); then
    fail "head pads found on $("$JQ" -c '[.[].line]' <<<"$pads") lines, not two or more, each held or touched twice: the pins are not changed (report: $report)"
    return 1
  fi
  # The baseline only from a discover-head that measured it (rest and reads),
  # so an older pai-controls is never given a key it refuses.
  "$JQ" --argjson pads "$pads" \
    '.head_pads = [$pads | to_entries[] | {name: "head-\(.key + 1)"} + (.value | {line, active_low, pull})]
     | if all($pads[]; .reads != null and .rest_changes != null)
       then .head_rest = [$pads | to_entries[] | {name: "head-\(.key + 1)",
         rest: (if .value.active_low then "high" else "low" end), reads: .value.reads}]
       else del(.head_rest) end' "$PINS" >"$out" \
    || { fail "could not write the head pads into $out"; return 1; }
  say "head pads: $("$JQ" -c '[.head_pads[] | {line, active_low}]' "$out"), rest: $("$JQ" -c '.head_rest // "not measured"' "$out")"
  # A test input's lines were read with the probes forced off, so its pads
  # would all be written active-high: they go beside the live pins, never
  # into them (#2915's P2).
  if [[ -n ${HEAD_LINES_FROM:-} ]]; then
    mv -f "$out" "$PINS.test-input" || { fail "could not write the found lines to $PINS.test-input"; return 1; }
    say "test input: live pins not written, found lines in $PINS.test-input"
    return 0
  fi
  # The profile is copied aside and the new pins renamed over it, so the
  # pins file is never missing or half written.
  cp -p "$PINS" "$PINS.before-factory-$STAMP" && mv -f "$out" "$PINS" || { fail "could not put the head pads in place"; return 1; }
  say "head pads in $PINS; the profile's kept as $PINS.before-factory-$STAMP"
  "$SYSTEMCTL" restart pai-controls || { fail "pai-controls did not restart with the head pads"; return 1; }
}

step_touch() {
  [[ -r $PINS ]] || { fail "no pins file at $PINS"; return 1; }
  # An MPR121 pins file names its chip in a top-level "base" (controls.md).
  if grep -q '"base"' "$PINS"; then
    say "the base strip is off (controls.md): its calibration is skipped; the head pads are found as on any lamp"
  fi
  step_head_pads
}

# One public key per purpose. Missing optional Store material never copies
# the update key, and provisioning either key changes no service or switch.
place_key() {
  local kind=$1 source=$2 destination=$3 option=$4 required=$5 bytes encoded canonical
  if [[ -z $source ]]; then
    if [[ -e $destination ]]; then
      source=$destination
    elif [[ $required == 0 ]]; then
      say "no Store key supplied: Store stays off; use --store-key FILE when its public key is available"
      return 0
    else
      fail "no $kind key: give the owner's public half with $option FILE"
      return 1
    fi
  fi
  [[ -r $source && -f $source ]] || { fail "cannot read $source"; return 1; }
  # The public half: one line of base64, exactly 32 bytes of Ed25519.
  # Rust's reader rejects internal whitespace and noncanonical pad bits.
  # Validate the bytes we will actually copy, not a newline-stripped form.
  encoded=$(cat "$source")
  [[ $encoded =~ ^[A-Za-z0-9+/]{43}=$ ]] || { fail "$source is not a 32-byte Ed25519 public key in base64 on one line"; return 1; }
  if ! bytes=$(printf '%s' "$encoded" | base64 -d 2>/dev/null | wc -c | tr -d ' '); then
    fail "$source is not a 32-byte Ed25519 public key in base64"
    return 1
  fi
  [[ $bytes == 32 ]] || { fail "$source is not a 32-byte Ed25519 public key in base64 (decoded $bytes bytes)"; return 1; }
  canonical=$(printf '%s' "$encoded" | base64 -d | base64 | tr -d '\n')
  [[ $canonical == "$encoded" ]] || { fail "$source is not canonical base64"; return 1; }
  if [[ -e $destination || -L $destination ]]; then
    [[ ! -L $destination ]] || { fail "$destination is a link: not followed"; return 1; }
    cmp -s "$source" "$destination" && { say "the same $kind key is already in $destination"; return 0; }
    fail "a different key is already in $destination: not replaced"
    return 1
  fi
  if [[ $WRITE == 1 ]]; then
    install -d -m 0755 "$(dirname "$destination")" && install -m 0644 "$source" "$destination" \
      || { fail "could not place $destination"; return 1; }
    say "the $kind key is in $destination"
  else
    say "would place $source as $destination (dry)"
  fi
}

step_key() {
  place_key update "$KEY" "$KEY_PUB" --update-key 1 || return 1
  place_key Store "$STORE_KEY" "$STORE_KEY_PUB" --store-key 0
}

# head_move is checked only on a lamp at rest and standing, and never stands
# one up itself (selftest.md); with the voice down nothing else does, so it
# stayed not_checked (#2232). The running pai-body, the one the self-test
# reads, is told "listening" on its own mood socket, as the voice tells it:
# it stands (--stand-seconds 6), rests again 1.5 s after the last one
# (MOOD_STALE), standing, and folds by itself --awake-seconds (90) after it,
# however this script ends. Said a few times: a voice that is up tells it
# "resting" every 40 ms, and the body keeps the newest in each step.
# pai-expression asks the body on expression/body all the time (its resting
# breath), and the body keeps only the newest request, so head_move stays
# not_checked while it runs, and needs a minute with nobody else asking
# (lamp-52e6 on #2238: "asked to move 0 s ago by someone else"). So it is
# stopped, the minute waited, and then the lamp stood: the stand comes after
# the minute, so that the lamp has not folded again (--awake-seconds 90).
BODY_MOOD=$ROOT/run/pai-body/mood.sock
HEAD_STOOD=0
stand_for_head() {
  local body_state tenths=0
  # A lamp paused by an earlier pass (below) takes every mood as rest and
  # would not stand; the pause is the steps' own, so it is cleared first.
  if [[ -x $KEEPER_BIN ]] && ! "$KEEPER_BIN" resume; then
    fail "could not resume the lamp with $KEEPER_BIN before the head check"
    return 1
  fi
  body_state=$("$SYSTEMCTL" is-active pai-body 2>/dev/null)
  # Step 1 needs pai-body stopped and nothing after it starts it again, so a
  # body not running is started here, whatever step the run began at, and
  # given BODY_START_WAIT at most for its mood socket, as addon-say.sh waits
  # for the voice's (#2818); a self-test without it leaves head_move unchecked.
  if [[ $body_state != active ]]; then
    say "pai-body is $body_state: starting it; waiting up to ${BODY_START_WAIT} s for its mood socket"
    "$SYSTEMCTL" start pai-body || { fail "could not start pai-body: fix it (journalctl -u pai-body says why) before the self-test, which checks head_move only on a running body"; return 1; }
    until [[ $("$SYSTEMCTL" is-active pai-body 2>/dev/null) == active && -S $BODY_MOOD ]]; do
      ((tenths < BODY_START_WAIT * 10)) \
        || { fail "pai-body did not come up with $BODY_MOOD within ${BODY_START_WAIT} s: fix it (journalctl -u pai-body says why) before the self-test, which checks head_move only on a running body"; return 1; }
      pause 0.1
      tenths=$((tenths + 1))
    done
  fi
  if [[ $("$SYSTEMCTL" is-active pai-expression 2>/dev/null) == active ]]; then
    "$SYSTEMCTL" stop pai-expression || { fail "could not stop pai-expression"; return 1; }
    EXPRESSION_STOPPED=1
    say "pai-expression stopped for the head's small move; waiting ${QUIET_WAIT} s for the body to be left alone"
    pause "$QUIET_WAIT"
  fi
  say "standing the lamp up for the head's small move"
  local _
  for _ in 1 2 3 4 5; do
    "$MOOD_BIN" --socket "$BODY_MOOD" --mood listening --level 128 \
      || { fail "could not tell pai-body to stand on $BODY_MOOD"; return 1; }
    pause 0.2
  done
  pause "$HEAD_STAND_WAIT"
  HEAD_STOOD=1
}

# The self-test reads each part from its running owner (selftest.md): the
# microphones and the ring from pai-voice, the room's from pai-ears, the
# camera from pai-eyes, the pads from pai-controls, the servos from
# pai-body, the air from pai-air. On a product lamp every one of them waits
# for setup's marker, so on a lamp not set up the body never starts (lamp-52e6
# with the V2 image on 2026-10-26: step 4 timed out on its mood socket, the
# unit skipped for that condition) and every part would be not_checked, exit
# 3, which counts as done: a pass that checked nothing. So step 4 runs on a
# lamp set up from the app (--from 4), and the 5 s reset makes it unset again
# before it is packed; the reset keeps what steps 1 to 3 wrote (lamp.env, the
# pins file, /etc/lampOS/update) and the self-test's own record.
SELFTEST_DIR=$ROOT/var/lib/pai/selftest
SETUP_DONE=$ROOT/var/lib/pai-setup/done
RESET_PLAN=$ROOT/etc/pai/setup/reset-plan.json
step_selftest() {
  if [[ ! -e $SETUP_DONE ]]; then
    if [[ $WRITE != 1 ]]; then
      say "the lamp is not set up: a written step 4 refuses until it is (set it up from the app, run --from 4, then hold the button 5 s, the reset, before packing)"
      return 0
    fi
    fail "the lamp is not set up, so its parts are not running and the self-test would check nothing: set it up from the app, run this again with --from 4, then hold the button 5 s (the reset) before packing"
    return 1
  fi
  if [[ $WRITE != 1 ]]; then
    say "would run: $SELFTEST_BIN --occasion factory --dir $SELFTEST_DIR (dry; it stands the lamp up for head_move, asks for a touch, moves the head a little and lights the ring)"
    return 0
  fi
  ask "the self-test: the lamp stands up for the head's small move (keep a hand by the arm as it rises, not on it, and say stop at any time), then it moves the head a little, lights the ring, and asks for a swipe, a touch on the head and a press of the button." || return 1
  stand_for_head || return 1
  "$SELFTEST_BIN" --occasion factory --dir "$SELFTEST_DIR"
  local status=$?
  expression_back
  [[ $HEAD_STOOD == 1 ]] && say "the lamp folds by itself within 90 s of standing (pai-body's --awake-seconds)"
  # Exit 3, a part not checked, counts as the unit's success (selftest.md).
  [[ $status == 0 || $status == 3 ]] || { fail "the self-test found a part that failed (exit $status)"; return 1; }
  # Passed, the lamp is still set up as the bench left it: the factory's
  # Wi-Fi, the factory account's link, and any face or name onboarding kept.
  # Every one of those is on the reset plan's wipe list, but only a reset
  # someone remembers wipes them (reviewer-three's P2 on `547d568f0`), so the
  # step asks for it and runs it, as the button does: setup's reset-now on
  # the lamp's plan, in a unit of its own, which reboots into setup. What
  # steps 1 to 3 wrote is kept. The account's side is the app's: the lamp is
  # removed from the factory account there (Backend2 on #3555).
  if ASK_ANSWER=${ASK_RESET_ANSWER:-${ASK_ANSWER:-}} ask "the reset, now: the lamp forgets the bench's Wi-Fi, the factory account and any face or name it was given, keeps what steps 1 to 3 wrote, and reboots into setup, unset."; then
    [[ -e $RESET_PLAN ]] || { fail "the self-test passed, but there is no reset plan at $RESET_PLAN: hold the button 5 s (the reset), then remove the lamp from the factory account in the app, then pack"; return 1; }
    # The lamp is stopped first, and each part waited on. The reset's own
    # `systemctl stop pai.target` returns once the target's job is done,
    # before its parts have stopped (systemd 252: 0.04 s, the part's write on
    # stop 3.1 s later), so a part that writes as it stops wrote back into
    # what the reset had just emptied: on lamp-29e7 on 26 Oct, Voice's
    # onboarding commit kept the factory session's steps, and the customer
    # got no first five minutes. Named, each part's stop is waited for. The
    # path unit goes first: with setup's marker still there, it starts the
    # target again.
    local listed parts
    listed=$("$SYSTEMCTL" show -p ConsistsOf --value pai.target) \
      || { fail "the self-test passed, but the lamp's parts could not be read to stop them before the reset (systemctl show -p ConsistsOf pai.target): run this again with --from 4; do not pack it"; return 1; }
    read -ra parts <<<"$listed"
    # ${parts[@]+...}: an empty list under set -u (bash 3.2 reads it as unset).
    "$SYSTEMCTL" stop pai-setup-done.path && "$SYSTEMCTL" stop pai.target ${parts[@]+"${parts[@]}"} \
      || { fail "the self-test passed, but the lamp could not be stopped before the reset (journalctl says why): run this again with --from 4; do not pack it"; return 1; }
    say "the lamp is stopped, every part finished: ${parts[*]-none listed}"
    say "resetting: the lamp reboots into setup now. Then remove it from the factory account in the app, and pack it."
    "$SYSTEMD_RUN" --no-block --collect --unit=pai-setup-wipe --property=Type=oneshot \
      "$SETUP_BIN" reset-now --plan "$RESET_PLAN" --enable \
      || { fail "could not start the reset: hold the button 5 s (the reset), then remove the lamp from the factory account in the app, then pack"; return 1; }
    return 0
  fi
  # Not reset: an up voice wakes the lamp to anyone talking, and an awake
  # lamp stands (#2818 on lamp-52e6, in a talking office; a factory is no
  # quieter). The keeper's pause (keeper.md), where there is one, makes
  # every mood rest and drops calls, looks and Expression's requests, so the
  # body folds once its awake time runs out and holds there; it lives in
  # /run. The product image has no keeper (lamp-52e6, 26 Oct).
  if [[ -x $KEEPER_BIN ]]; then
    "$KEEPER_BIN" pause || { fail "could not pause the lamp with $KEEPER_BIN, so it would wake to the room and stand: the steps passed, but the arm is not left at rest"; return 1; }
    say "the lamp is paused until it is next started: it folds and stays at rest, taking no turn"
  fi
  fail "the self-test passed, but the lamp is NOT READY TO PACK: it is still set up with the bench's Wi-Fi, the factory account and any face or name. Hold the button 5 s (the reset), then remove the lamp from the factory account in the app, then pack"
  return 1
}

say "lamp $UNIT_ID, $MODE, from step $FROM"
NAMES=("" "the body's poses" "the touch pads" "the update key" "the self-test")
FUNCS=("" step_body step_touch step_key step_selftest)
for n in 1 2 3 4; do
  [[ $n -lt $FROM || $n -gt $TO ]] && continue
  say "step $n of 4, ${NAMES[$n]}"
  if ! "${FUNCS[$n]}" || ! listeners_back; then
    echo "factory: step $n (${NAMES[$n]}) failed; steps after it were not run. Fix it and go on with --from $n." >&2
    exit 1
  fi
  say "step $n done"
done
if [[ $FROM == 1 && $TO == 4 ]]; then say "all four steps done ($MODE)"; else say "steps $FROM to $TO done ($MODE)"; fi
