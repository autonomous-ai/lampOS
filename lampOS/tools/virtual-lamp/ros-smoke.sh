#!/usr/bin/env bash
# ros-smoke.sh [--lamp HOST[:PORT]]: the ROS-style door (docs/ros-door.md) against an ALREADY
# PAIRED virtual lamp, with LAMP_CONTROL_ROS=on and the pairing holding the bus grant.
# tools/virtual-lamp-docker.sh prints how to pair; export LAMPOS_HOME as it says, THEN run this
# (it never starts or pairs anything itself). Six checks, one PASS/FAIL line each with its
# seconds; exit 1 on the first FAIL. Never prints a key: LAMPOS_HOME only names a folder, and
# every check runs the real `lamp` command (lampos.cli:main, which dispatches ls/echo/hz/pub/
# call/fast/slow/move to lampos.ros.cli), never a raw door frame.
# Bash 3.2 safe (sim-2's launcher-bash32-test.sh): no arrays past "$@", no associative arrays.
#   needs: python3 with lampos installed (pip install -e lampOS/sdk/python, or the venv ros-smoke
#   runs under already has it); LAMPOS_HOME pointing at a paired Keyring. PYTHON picks the
#   interpreter (default python3): set it to a venv's, such as a test's own, when "python3" on
#   PATH is a bare system one without lampos.
set -u
HERE=$(cd "$(dirname "$0")/../.." && pwd)   # .../lampOS
PY_DIR="$HERE/sdk/python"
PYTHON="${PYTHON:-python3}"
LAMP_HOST=""
if [ "${1:-}" = "--lamp" ]; then
  if [ -z "${2:-}" ]; then echo "ros-smoke: --lamp needs HOST[:PORT]" >&2; exit 2; fi
  LAMP_HOST="$2"
fi

cli() {
  # lampos.cli:main only reads argv[0] to route a kit-style verb to lampos.ros.cli, so the verb
  # must come first; --lamp (every ROS_VERBS subcommand's own) comes after it, not before.
  verb=$1; shift
  if [ -n "$LAMP_HOST" ]; then
    (cd "$PY_DIR" && "$PYTHON" -m lampos.cli "$verb" --lamp "$LAMP_HOST" "$@")
  else
    (cd "$PY_DIR" && "$PYTHON" -m lampos.cli "$verb" "$@")
  fi
}

STATUS=0
now() { date +%s; }
pass() { echo "ros-smoke: PASS $1 (${2}s)"; }
fail() { echo "ros-smoke: FAIL $1 (${2}s): $3" >&2; STATUS=1; }

# (1) lamp ls: the allow-list's own names, and never voice/heard.
began=$(now)
out=$(cli ls --json 2>&1); code=$?
took=$(($(now) - began))
if [ "$code" -ne 0 ]; then
  fail "ls" "$took" "exit $code: $out"
else
  missing=""
  for want in room/presence light/state body/joint_states voice/say body/mood light/request; do
    case "$out" in *"\"$want\""*) ;; *) missing="$missing $want";; esac
  done
  case "$out" in
    *"voice/heard"*) fail "ls" "$took" "lists voice/heard: never allowed (docs/ros-door.md)" ;;
    *'"topic": "light/request"'*|*'"topic":"light/request"'*)
      fail "ls" "$took" "light/request under topics: it is a service and the one command topic, never a bus topic" ;;
    *) if [ -n "$missing" ]; then fail "ls" "$took" "missing:$missing"; else pass "ls" "$took"; fi ;;
  esac
fi

# (2) lamp echo room/presence --once --timeout 10 --json: the kept value, at once.
began=$(now)
out=$(cli echo room/presence --once --timeout 10 --json 2>&1); code=$?
took=$(($(now) - began))
if [ "$code" -eq 0 ]; then pass "echo room/presence" "$took"; else fail "echo room/presence" "$took" "exit $code: $out"; fi

# (3) lamp call voice/say '{"text":"hi"}': spoken (exit 0), or a clean refusal (exit 1 with an
# outcome in the answer) — never a timeout, a crash, or "can't connect".
began=$(now)
out=$(cli call voice/say '{"text":"hi"}' --json 2>&1); code=$?
took=$(($(now) - began))
case "$code" in
  0) pass "call voice/say" "$took" ;;
  1) case "$out" in
       *outcome*) pass "call voice/say" "$took" ;;
       *) fail "call voice/say" "$took" "exit 1, not a clean refusal: $out" ;;
     esac ;;
  *) fail "call voice/say" "$took" "exit $code: $out" ;;
esac

# (4) a client may publish only in its own namespace (app/<id>/... or demo/...): demo/smoke is
# taken, body/mood (an allow-listed name, reached only by a service, never by a publish) refused.
began=$(now)
out=$(cli pub demo/smoke '{"n":1}' --json 2>&1); code=$?
took=$(($(now) - began))
if [ "$code" -eq 0 ]; then pass "pub demo/smoke" "$took"; else fail "pub demo/smoke" "$took" "exit $code: $out"; fi

began=$(now)
out=$(cli pub body/mood '{}' --json 2>&1); code=$?
took=$(($(now) - began))
if [ "$code" -ne 0 ]; then pass "pub body/mood refused" "$took"; else fail "pub body/mood refused" "$took" "exit 0, should be refused: $out"; fi

# (5) lamp/socket, memory/call, actions/call and apps/* are never exposed on this layer
# (docs/ros-door.md): a call says it is no service of this lamp's, one way or another.
began=$(now)
out=$(cli call lamp/socket '{}' --json 2>&1); code=$?
took=$(($(now) - began))
if [ "$code" -eq 0 ]; then
  fail "call lamp/socket" "$took" "exit 0: lamp/socket must never answer"
else
  case "$out" in
    *"no such service"*|*"no service"*) pass "call lamp/socket" "$took" ;;
    *) fail "call lamp/socket" "$took" "did not say it is no service: exit $code: $out" ;;
  esac
fi

# (6) light/request: the one command topic (docs/ros-door.md "One command topic"). A normal
# (not private) lamp takes the claim: the publish itself is accepted here too, as any other.
began=$(now)
out=$(cli pub light/request '{"claim":{"source":"skill:ros-smoke","priority":"skill","clock_id":"boot","until_us":99999999999999},"light":{"on":true,"colour":"orange","level":3}}' --json 2>&1); code=$?
took=$(($(now) - began))
if [ "$code" -eq 0 ]; then pass "pub light/request" "$took"; else fail "pub light/request" "$took" "exit $code: $out"; fi

exit $STATUS
