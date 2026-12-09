#!/usr/bin/env bash
# #9998 (b) on the virtual lamp: the real lamp-control and lamp-voice in the container (lamp-sim), with
# LAMP_CONTROL_MUTE_REHOLD=on for lamp-control. A program paired the way it pairs with a real lamp (grant hear) holds
# this computer's mute (listen.set false). The voice is then ended (SIGTERM) and lamp-sim starts it again, so
# lamp-control's say connection to the voice is replaced. Counts only: lamp-control's own lines, and the SDK's answers.
#   vlamp.sh IMAGE      needs docker, node 20.11+, python3; run from a lampOS checkout (sdk/js beside tools/).
set -uo pipefail
IMAGE=${1:?usage: vlamp.sh IMAGE}
HERE=$(cd "$(dirname "$0")/../../.." && pwd)            # .../lampOS
NAME=lampos-rehold-$$
FOLDER=$(mktemp -d); chmod 700 "$FOLDER"
freeport() { python3 -c 'import socket; s = socket.socket(); s.bind(("127.0.0.1", 0)); print(s.getsockname()[1])'; }
DOOR=$(freeport); PAGE=$(freeport)
tmp=(--tmpfs "/lamp:rw,mode=0700,uid=1000,gid=1000,size=128m" --tmpfs "/run/lampos-tasks:rw,mode=0700,uid=1000,gid=1000,size=1m")
fail() { echo "rehold: FAIL: $*" >&2; docker logs "$NAME" 2>&1 | tail -n 30 >&2; exit 1; }
trap 'docker rm -f "$NAME" >/dev/null 2>&1; rm -rf "$FOLDER"' EXIT
count() { docker logs "$NAME" 2>&1 | grep -cF -- "$1"; }
# Reads the whole log (grep -q would stop early, and pipefail would count docker's SIGPIPE as a miss).
logs_have() { [ "$(docker logs "$NAME" 2>&1 | grep -cE -- "$1")" -gt 0 ]; }
docker run -d --init --name "$NAME" "${tmp[@]}" -e "LAMP_DOOR_PORT=$DOOR" -e "LAMP_PAGE_PORT=$PAGE" \
  -e LAMPOS_VOICE_RELAY_KEY=not-a-key -e LAMPOS_VOICE_RELAY_URL=https://relay.invalid/ai -e LAMP_CONTROL_MUTE_REHOLD=on \
  -p "127.0.0.1:$DOOR:$DOOR" -p "127.0.0.1:$PAGE:$PAGE" "$IMAGE" >/dev/null || fail "docker run"
for _ in $(seq 1 120); do logs_have '^lamp-voice second: the voice is ' && break; sleep 1; done
logs_have '^lamp-voice second: the voice is ' || fail "the real voice did not come up"
line=""
for _ in $(seq 1 30); do line=$(docker exec "$NAME" node /opt/lampos/lampOS/tools/virtual-lamp/pair.mjs --name rehold --grants hear 2>/dev/null) && [ -n "$line" ] && break; sleep 1; done
[ -n "$line" ] || fail "no pairing line"
(cd "$FOLDER" && LAMPOS_HOME="$FOLDER/sdk" node "$HERE/sdk/js/src/cli.js" ${line#lamp } > "$FOLDER/pair.out" 2>&1) || { tail -n 5 "$FOLDER/pair.out" | sed "s/[0-9a-f]\{16,\}/<hex>/g" >&2; fail "pairing"; }
echo "rehold: paired (grant hear)"
starts_before=$(count 'lamp-voice second: the voice is ')
# lamp-voice serve ended with SIGTERM, as a stop is asked (the image has no pkill): found by its command line in /proc.
export KILLVOICE='for d in /proc/[0-9]*; do case "$(tr "\0" " " < $d/cmdline 2>/dev/null)" in /*/lamp-voice\ serve\ *) kill -TERM "${d#/proc/}" 2>/dev/null;; esac; done; true'
LAMPOS_HOME="$FOLDER/sdk" node --input-type=module -e "
import { Lamp } from '$HERE/sdk/js/src/index.js';
import { execFileSync } from 'node:child_process';
const lamp = await Lamp.connect();
const done = [];
try { lamp.on('done', (event) => done.push(event)); } catch {}
const held = await lamp.setListening(false);
console.log('rehold: listen.set false ->', JSON.stringify(held));
if (held?.mute !== 'held') process.exit(2);
try { execFileSync('docker', ['exec', '$NAME', 'sh', '-c', process.env.KILLVOICE]); } catch (error) { console.log('rehold: the kill said', error.status); }
const ended = Date.now();
console.log('rehold: the voice ended (SIGTERM)');
const until = Date.now() + 45000;
let again = 0;
while (Date.now() < until) {
  await new Promise((go) => setTimeout(go, 500));
  again = Number(execFileSync('sh', ['-c', 'docker logs $NAME 2>&1 | grep -c \"mute is held again\" || true']).toString().trim());
  if (again > 0) break;
}
console.log('rehold: held again lines', again, 'done events', done.length, 'ms from the end to held again', again > 0 ? Date.now() - ended : 'none');
const still = await lamp.setListening(false);
console.log('rehold: listen.set false again ->', JSON.stringify(still));
const lifted = await lamp.setListening(true);
console.log('rehold: listen.set true ->', JSON.stringify(lifted));
await lamp.close?.();
process.exit(again === 1 && done.length === 0 && still?.mute === 'held' && lifted?.mute === 'lifted' ? 0 : 3);
" ; sdk=$?
echo "rehold: counts: real voice started $(count 'lamp-sim: real voice started'), voice lines $starts_before -> $(count 'lamp-voice second: the voice is '), asked again $(count 'mute go: asked again'), held again $(count 'mute is held again'), lifted by the voice $(count 'mute was lifted by the voice')"
[ "$sdk" -eq 0 ] || fail "the SDK's checks (exit $sdk)"
[ "$(count 'mute go: asked again')" -eq 1 ] && [ "$(count 'mute is held again')" -eq 1 ] && [ "$(count 'mute was lifted by the voice')" -eq 0 ] || fail "lamp-control's counts"
echo "rehold: PASS"
