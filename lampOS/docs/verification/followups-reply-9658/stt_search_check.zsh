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
# once from it with LAMP_SECOND_STT_SEARCH='hey lamp', and the folder removed on
# any exit. No unit, drop-in, config or installed file is touched; nothing is played.
# Only the numeric search summary leaves the lamp. A missing summary or failed
# command is an incomplete check. Run once, without an automatic retry.
set -eu
setopt EXTENDED_GLOB
VOICE_SHA256=015a7fb58238823d4bdd72bdcff015aa491c00e37f2fe8e7ea2e674630f35ec3
BIN=${1:?BINARY} WAV=${2:?CALL_16K.wav} ENV_FILE=${3:-} OUT=${4:-./stt-search-$(date +%H%M%S)}
[[ -n $ENV_FILE ]] && source $ENV_FILE
: ${LAMP_SSH:?LAMP_SSH not set (from the environment or ENV_FILE)}
[[ $(shasum -a 256 $BIN | cut -d' ' -f1) == $VOICE_SHA256 ]] || { print -u2 "BINARY isn't #10390's build"; exit 2; }
[[ -e $OUT ]] && { print -u2 "OUT_DIR exists: give a new one"; exit 2; }
mkdir -p $OUT
SSHO=(-o BatchMode=yes -o ConnectTimeout=10)
DIR=$(ssh $SSHO $LAMP_SSH 'mktemp -d /var/tmp/stt-search-XXXXXXXX') || exit 2
[[ $DIR == /var/tmp/stt-search-[[:alnum:]](#c8) ]] || { print -u2 "invalid scratch path"; exit 2; }
cleanup() {
  ssh $SSHO $LAMP_SSH "rm -f -- $DIR/call.wav $DIR/lamp-voice && rmdir -- $DIR" ||
    { print -u2 "remove the hand-check scratch folder on the lamp: $DIR"; return 1; }
}
trap 'cleanup || exit 2' EXIT
trap 'exit 1' INT TERM HUP
# The Mac's ssh wrapper reaches the lamp.
ssh $SSHO $LAMP_SSH "cat > $DIR/lamp-voice" < $BIN
ssh $SSHO $LAMP_SSH "cat > $DIR/call.wav" < $WAV
there=$(ssh $SSHO $LAMP_SSH "chmod 0700 $DIR/lamp-voice && sha256sum $DIR/lamp-voice")
[[ ${there%% *} == $VOICE_SHA256 ]] || { print -u2 "binary hash differs on the lamp"; exit 2; }

# Filter inside the remote pipe. Transcripts and diagnostics never cross ssh.
# pipefail preserves a failed request, even if it emitted a partial summary.
if ! summary=$(ssh $SSHO $LAMP_SSH "bash -s -- $DIR" <<'REMOTE'
set -euo pipefail
config=/etc/lampOS/voice/second.json
# The binary can also use a direct provider or omit search on other languages.
# Check the route before spending the single request. Never print config values.
sudo -n python3 -I - "$config" 2>/dev/null <<'CONFIG'
import json
import sys
with open(sys.argv[1]) as file:
    settings = json.load(file)
language = (settings.get("stt_language") or "en").strip()
direct = (settings.get("deepgram_credential_file") or "").strip()
sys.exit(bool(direct) or not (language == "en" or language.startswith("en-")))
CONFIG
sudo -n env -u LAMP_LANGUAGE_FILE -u LAMP_SECOND_FLUX LAMP_SECOND_STT_SEARCH='hey lamp' timeout 120 "$1/lamp-voice" \
  stt-check "$config" "$1/call.wav" 1 2>&1 |
  LC_ALL=C awk '
    /^lamp-voice second: request 1 heard: words [0-9]+, under 0\.65: [0-9]+; search 1: (no hit|best [0-9]+\.[0-9]+ at [0-9]+\.[0-9]+ s)$/ {
      answer = $0
      summaries++
    }
    END { if (summaries != 1) exit 2; print answer }'
REMOTE
); then
  print -u2 "incomplete hand check"
  exit 2
fi
print -r -- "$summary" > $OUT/check.txt
print -r -- "$summary"
