#!/usr/bin/env bash
# smoke.sh IMAGE: the container end to end (sim-2, 30 Nov): the image comes up with the ports on 127.0.0.1 only, the page answers with
# no key (a foreign Host or Origin is refused), the pairing for a program on this computer lands in the mounted folder, and the host's own SDK (node, sdk/js) drives
# the lamp through the published door: a gesture and a move of poses, each answered by the body. Exit 0 when all of it held.
#   needs: docker, node 20.11 or newer, curl, python3. Two free ports on 127.0.0.1 (LAMPOS_DOOR_PORT / LAMPOS_PAGE_PORT, else the kernel's).
set -u
IMAGE=${1:?usage: smoke.sh IMAGE}
HERE=$(cd "$(dirname "$0")/../.." && pwd)               # .../lampOS
NAME=lampos-virtual-smoke-$$
FOLDER=$(mktemp -d)
freeport() { python3 -c 'import socket; s = socket.socket(); s.bind(("127.0.0.1", 0)); print(s.getsockname()[1])'; }
DOOR=${LAMPOS_DOOR_PORT:-$(freeport)}; PAGE=${LAMPOS_PAGE_PORT:-$(freeport)}
user=(); uid=1000; gid=1000
if [ "$(uname -s)" = Linux ]; then uid="$(id -u)"; gid="$(id -g)"; user=(--user "$uid:$gid"); fi
tmp=(--tmpfs "/lamp:rw,mode=0700,uid=$uid,gid=$gid,size=128m")
fail() { echo "smoke: FAIL: $*" >&2; docker logs "$NAME" 2>&1 | tail -n 25 >&2; exit 1; }
trap 'docker rm -f "$NAME" >/dev/null 2>&1; rm -rf "$FOLDER"' EXIT
chmod 700 "$FOLDER"
docker run -d --init --name "$NAME" ${user[@]+"${user[@]}"} "${tmp[@]}" -e "LAMP_DOOR_PORT=$DOOR" -e "LAMP_PAGE_PORT=$PAGE" -e LAMPOS_VOICE_RELAY_KEY=not-a-key -e LAMPOS_VOICE_RELAY_URL=https://relay.invalid/ai -p "127.0.0.1:$DOOR:$DOOR" -p "127.0.0.1:$PAGE:$PAGE" -v "$FOLDER:/pairing" "$IMAGE" >/dev/null || fail "docker run"
for _ in $(seq 1 150); do [ -s "$FOLDER/pair.json" ] && break; sleep 0.5; done
[ -s "$FOLDER/pair.json" ] || fail "no pair.json in the mounted folder after 75 s"
echo "smoke: pairing written: $(tr -d '\n' < "$FOLDER/pair.json")"
for _ in $(seq 1 60); do docker logs "$NAME" 2>&1 | grep -q 'Open this on this computer' && break; sleep 0.5; done
url=$(docker logs "$NAME" 2>&1 | grep -oE 'http://localhost:'$PAGE'/[^ ]*' | head -n 1)
[ "$url" = "http://localhost:$PAGE/" ] || fail "the page address printed was not the plain http://localhost:$PAGE/ (got: $url)"
# No key: the plain address works, as the host's browser sends it (Host: localhost:PAGE, the published port's number); another Host (DNS rebinding) or another
# website's Origin is refused.
code=$(curl -s -o /dev/null -w '%{http_code}' -H "Host: localhost:$PAGE" "http://127.0.0.1:$PAGE/") ; [ "$code" = 200 ] || fail "the plain page answered $code"
bad=$(curl -s -o /dev/null -w '%{http_code}' -H "Host: evil.example:$PAGE" "http://127.0.0.1:$PAGE/") ; [ "$bad" = 403 ] || fail "a foreign Host was answered $bad"
other=$(curl -s -o /dev/null -w '%{http_code}' -H "Host: localhost:$PAGE" -H "Origin: http://evil.example" "http://127.0.0.1:$PAGE/") ; [ "$other" = 403 ] || fail "a foreign Origin was answered $other"
# The real voice (a dummy relay key and an address that never resolves: nothing leaves this computer): lamp-voice, lamp-controls and the
# systemctl stand-in are in the image, and lamp-sim started the voice on the second route (the voice's own line about its model/speech).
voice_up=""
for _ in $(seq 1 60); do docker logs "$NAME" 2>&1 | grep -q '^lamp-voice second: the voice is ' && { voice_up=1; break; }; sleep 1; done
[ -n "$voice_up" ] || fail "lamp-voice did not start on the second route (it is in the image, with lamp-controls and a systemctl stand-in)"
# And it stays up: the first try holds (a try that ended would say "did not start": the mic publisher's rescan once made every try end).
sleep 12
! docker logs "$NAME" 2>&1 | grep -q 'the real voice did not start' || fail "the real voice ended after it started"
echo "smoke: the real voice started on the second route and held for 12 s (dummy key, no network)"
echo "smoke: the plain page address answers without a key ($code); a foreign Host ($bad) and a foreign Origin ($other) are refused"
# Not on the network: the door and the page are published on the host's loopback only.
published=$(docker port "$NAME" | tr '\n' ' ')
case "$published" in *0.0.0.0*|*'[::]'*) fail "a port is published beyond 127.0.0.1: $published";; esac
echo "smoke: published on loopback only: $published"
# The host's own SDK, with nothing but LAMPOS_HOME pointing at the mounted folder's keyring.
[ -d "$HERE/sdk/js/node_modules/ws" ] || (cd "$HERE/sdk/js" && npm install --omit=dev --omit=optional --no-audit --no-fund >/dev/null 2>&1) || fail "npm install in sdk/js"
LAMPOS_HOME="$FOLDER/sdk" node --input-type=module -e "
import { Lamp } from '$HERE/sdk/js/src/index.js';
const lamp = await Lamp.connect();
console.log('smoke: connected, grants:', [...(lamp.grants ?? [])].join(',') || '(listed by hello)');
await lamp.gesture('nod', { wait: true });
console.log('smoke: gesture nod played');
await lamp.withLease(['body'], () => lamp.movePoses([{ pitch: 6, yaw: 8 }, { pitch: 4, roll: 8 }], { wait: true }));
console.log('smoke: movePoses played');
await lamp.close?.();
process.exit(0);
" || fail "the host SDK could not drive the lamp"
# The keys path as a user that is not 1000 (the image's home belongs to 1000): it must reach lamp-sim, not die in the entrypoint (Reviewer-four's P2).
# (`lamp-sim keys` with no subcommand prints the usage, or since the relay keys the keys file's place; either one means it got to lamp-sim.)
keys_out=$(docker run --rm --user 4242:4242 --tmpfs "/lamp:rw,mode=0700,uid=4242,gid=4242,size=16m" "$IMAGE" keys 2>&1) || true
case "$keys_out" in *usage:*lamp-sim*|*"keys file:"*) echo "smoke: keys reaches lamp-sim as uid 4242";; *) fail "keys as uid 4242 did not reach lamp-sim: $keys_out";; esac
echo "smoke: OK"
