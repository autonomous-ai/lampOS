#!/bin/zsh -f
# The hand check for #10390 (#9695, the PM's c7651425835 point 3): does Deepgram's Search
# return a hit on our streaming nova-3-general request, through the relay, for one played
# call? Run from Mac 2, under the lamp lock:
#
#   zsh -f stt_search_check.zsh BINARY CALL_16K.wav [ENV_FILE [OUT_DIR]]
#
# BINARY is #10390's build's lamp-voice (it must hash to VOICE_SHA256 below, here and on
# the lamp). CALL_16K.wav is one bank v2 call clip converted on Mac 2 to 16 kHz mono 16-bit
# (afconvert -f WAVE -d LEI16@16000 -c 1 A0.wav a0-16k.wav): a played bank clip, not room
# sound. On the lamp: a new folder under /var/tmp with those two files, `stt-check` run
# three rounds from it with LAMP_SECOND_STT_SEARCH='hey lamp', and the folder removed on
# any exit. No unit, drop-in, config or installed file is touched; nothing is played.
# Output keeps only the `heard:` lines (counts and confidences) and each round's timings;
# the words the service heard are cut from the round lines.
set -eu
VOICE_SHA256=__PIN__
BIN=${1:?BINARY} WAV=${2:?CALL_16K.wav} ENV_FILE=${3:-} OUT=${4:-./stt-search-$(date +%H%M%S)}
[[ -n $ENV_FILE ]] && source $ENV_FILE
: ${LAMP_SSH:?LAMP_SSH not set (from the environment or ENV_FILE)}
[[ $VOICE_SHA256 != __PIN__ ]] || { print -u2 "not pinned yet"; exit 2; }
[[ $(shasum -a 256 $BIN | cut -d' ' -f1) == $VOICE_SHA256 ]] || { print -u2 "BINARY isn't #10390's build"; exit 2; }
[[ -e $OUT ]] && { print -u2 "OUT_DIR exists: give a new one"; exit 2; }
mkdir -p $OUT
SSHO=(-o BatchMode=yes -o ConnectTimeout=10)
DIR=/var/tmp/stt-search-$(date +%H%M%S)
cleanup() { ssh $SSHO $LAMP_SSH "rm -rf $DIR" || print -u2 "REMOVE BY HAND: $DIR on the lamp"; }
trap cleanup EXIT
trap 'cleanup; trap - EXIT; exit 1' INT TERM HUP
ssh $SSHO $LAMP_SSH "mkdir -m 0755 $DIR"
# Over ssh, not scp: on Mac 2 only the session's ssh (first on PATH) reaches the lamp.
ssh $SSHO $LAMP_SSH "cat > $DIR/lamp-voice" < $BIN
ssh $SSHO $LAMP_SSH "cat > $DIR/call.wav" < $WAV
ssh $SSHO $LAMP_SSH "chmod 0755 $DIR/lamp-voice && sha256sum $DIR/lamp-voice" | cut -d' ' -f1 | read -r there
[[ $there == $VOICE_SHA256 ]] || { print -u2 "the copy on the lamp doesn't match"; exit 2; }
raw=$OUT/check.raw rc=0
ssh $SSHO $LAMP_SSH "sudo -n env LAMP_SECOND_STT_SEARCH='hey lamp' timeout 120 $DIR/lamp-voice stt-check /etc/lampOS/voice/second.json $DIR/call.wav 3" > $raw 2>&1 || rc=$?
# Only counts leave: the `heard:` lines, and each round's timings with its words cut.
grep -E 'heard: words [0-9]+|^round=' $raw \
  | sed -E 's/ words=.*$//' \
  | grep -v -i -E 'https?://|wss?://|bearer|authorization|api[_-]?key|secret|token=' > $OUT/check.txt || true
kept=$(wc -l < $OUT/check.txt | tr -d ' ') all=$(wc -l < $raw | tr -d ' ')
rm -f $raw
print "stt_search_check.zsh on $(date '+%F %T %z'); binary ${VOICE_SHA256[1,16]}; exit $rc; $kept of $all lines kept"
cat $OUT/check.txt
