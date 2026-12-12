#!/bin/zsh -f
# The wire probe on lamp-dbda for #9658 (12 Dec, the PM's ~13:10 gap): where a chat
# request's time goes on the lamp, cold against warm. Run from Mac 2, under the lamp
# lock, by the helper's drills chain:
#
#   zsh -f wire_probe.zsh [ENV_FILE [OUT_DIR]]
#
# LAMP_SSH comes from the environment, or from ENV_FILE when one is given (sourced for
# it only). OUT_DIR defaults to a new ./wire-probe-HHMMSS. On the lamp it runs the product's own binary,
# read-only: no unit, drop-in or file changed, no sound. 22 chat requests to the relay:
#   1. 5 runs of `--wire` (10 requests, each on a connection of its own: dns, tcp, tls,
#      send, first byte, first event, first words);
#   2. 2 runs of `--wire --kept` (12 requests: per size, a first one, one straight after
#      and one after 5 s idle, on one kept connection).
# The two env values are the voice unit's own (lamp-voice.service: LAMP_RELAY_ROUTES=on,
# LAMP_ACTIONS_DIR), so the probe reaches the relay address the voice would; the relay
# key is read from second.json as the voice reads it, never printed. Output is the
# probe's numbers and labels; any line with an address or a key word is dropped and
# counted, never shown.
set -eu
ENV_FILE=${1:-} OUT=${2:-./wire-probe-$(date +%H%M%S)}
[[ -n $ENV_FILE ]] && source $ENV_FILE
: ${LAMP_SSH:?LAMP_SSH not set (from the environment or ENV_FILE)}
[[ -e $OUT ]] && { print -u2 "OUT_DIR exists: give a new one"; exit 2; }
mkdir -p $OUT
SSHO=(-o BatchMode=yes -o ConnectTimeout=10)
PROBE='/opt/lampOS/voice/current/lamp-voice probe-cascade /etc/lampOS/voice/provider.json /etc/lampOS/voice/second.json'
ENVS='LAMP_RELAY_ROUTES=on LAMP_ACTIONS_DIR=/run/lampos-actions'
run() {   # $1 name, $2 the probe's arguments
  local raw=$OUT/$1.raw rc=0
  ssh $SSHO $LAMP_SSH "sudo -n env $ENVS timeout 180 $PROBE $2" > $raw 2>&1 || rc=$?
  # Only numbers and labels leave: drop anything that looks like an address or a credential.
  grep -v -i -E 'https?://|wss?://|bearer|authorization|api[_-]?key|secret|token=' $raw > $OUT/$1.txt || true
  local dropped=$(( $(wc -l < $raw) - $(wc -l < $OUT/$1.txt) ))
  rm -f $raw
  print "== $1: exit $rc, $(wc -l < $OUT/$1.txt | tr -d ' ') lines kept, $dropped dropped"
  cat $OUT/$1.txt
}
print "wire_probe.zsh on $(date '+%F %T %z'); binary: $(ssh $SSHO $LAMP_SSH 'sha256sum /opt/lampOS/voice/current/lamp-voice' | cut -c1-16)"
run cold '5 --wire'
run kept '2 --wire --kept'
