#!/bin/zsh -f
# The wire probe's "after" for #10352 (#9658, the PM's c7646035553: far connections,
# TCP over 100 ms, should go to 0). The same two probes as wire_probe.zsh (READ-OK
# c7644653544), run with the race build's own lamp-voice instead of the product's, so
# its addresses come in the race's order. Run from Mac 2, under the lamp lock:
#
#   zsh -f wire_probe_after.zsh BINARY [ENV_FILE [OUT_DIR]]
#
# BINARY is the artifact's lamp-voice on Mac 2:
#   gh run download 48942985781 --repo autonomous-ai/lampOS \
#     --name lampos-arm64-9fc025b97ec2a232c899c8c6a8feab1272917d84 -D <dir>
# It must hash to VOICE_SHA256 below, here and again on the lamp, or nothing runs.
# On the lamp: a new folder under /var/tmp with that one file, the two probes run from
# it, and the folder removed on any exit. No unit, drop-in, config or installed file is
# touched; no sound. 22 chat requests to the relay. LAMP_SSH comes from the environment,
# or from ENV_FILE (sourced for it only). Output is the probe's numbers and labels, the
# race's line among them; any line with a URL or a key word is dropped and counted, and a
# bare host on the target line, an IPv4 address or an IPv6 one is masked (Reviewer 3's P3).
set -eu
VOICE_SHA256=65c63d3cd27d416d0e4dc69802054dac4cdcf7fb456f834bc1c02b0c18b6c1de
BIN=${1:?BINARY} ENV_FILE=${2:-} OUT=${3:-./wire-probe-after-$(date +%H%M%S)}
[[ -n $ENV_FILE ]] && source $ENV_FILE
: ${LAMP_SSH:?LAMP_SSH not set (from the environment or ENV_FILE)}
[[ $(shasum -a 256 $BIN | cut -d' ' -f1) == $VOICE_SHA256 ]] || { print -u2 "BINARY isn't the race build"; exit 2; }
[[ -e $OUT ]] && { print -u2 "OUT_DIR exists: give a new one"; exit 2; }
mkdir -p $OUT
SSHO=(-o BatchMode=yes -o ConnectTimeout=10)
DIR=/var/tmp/race-probe-$(date +%H%M%S)
cleanup() { ssh $SSHO $LAMP_SSH "rm -rf $DIR" || print -u2 "REMOVE BY HAND: $DIR on the lamp"; }
trap cleanup EXIT
# A signal (an interrupt, a closed pipe) ends the run the same way: the folder goes.
trap 'cleanup; trap - EXIT; exit 1' INT TERM HUP PIPE
ssh $SSHO $LAMP_SSH "mkdir -m 0755 $DIR"
# Over ssh, not scp: on Mac 2 only the session's ssh (first on PATH) reaches the lamp.
ssh $SSHO $LAMP_SSH "cat > $DIR/lamp-voice" < $BIN
ssh $SSHO $LAMP_SSH "chmod 0755 $DIR/lamp-voice && sha256sum $DIR/lamp-voice" | cut -d' ' -f1 | read -r there
[[ $there == $VOICE_SHA256 ]] || { print -u2 "the copy on the lamp doesn't match"; exit 2; }
PROBE="$DIR/lamp-voice probe-cascade /etc/lampOS/voice/provider.json /etc/lampOS/voice/second.json"
ENVS='LAMP_RELAY_ROUTES=on LAMP_ACTIONS_DIR=/run/lampos-actions'
run() {   # $1 name, $2 the probe's arguments
  local raw=$OUT/$1.raw rc=0
  ssh $SSHO $LAMP_SSH "sudo -n env $ENVS timeout 180 $PROBE $2" > $raw 2>&1 || rc=$?
  grep -v -i -E 'https?://|wss?://|bearer|authorization|api[_-]?key|secret|token=' $raw \
    | sed -E -e 's/host=[^ ]+/host=<relay host>/' \
        -e 's/[0-9]{1,3}(\.[0-9]{1,3}){3}/<address>/g' \
        -e 's/\[?[0-9a-fA-F:]*::[0-9a-fA-F:]*\]?/<address>/g' \
        -e 's/\[?([0-9a-fA-F]{1,4}:){3,}[0-9a-fA-F]{1,4}\]?/<address>/g' > $OUT/$1.txt || true
  local dropped=$(( $(wc -l < $raw) - $(wc -l < $OUT/$1.txt) ))
  rm -f $raw
  print "== $1: exit $rc, $(wc -l < $OUT/$1.txt | tr -d ' ') lines kept, $dropped dropped"
  cat $OUT/$1.txt
}
print "wire_probe_after.zsh on $(date '+%F %T %z'); binary: ${VOICE_SHA256[1,16]} (the race build, from $DIR)"
run cold '5 --wire'
run kept '2 --wire --kept'
