#!/usr/bin/env bash
# smoke.sh IMAGE: the container end to end (sim-2, 30 Nov): the image comes up with the ports on 127.0.0.1 only, the page answers with
# no key (a foreign Host or Origin is refused), a program on this computer pairs the way it pairs with a real lamp (`pair` prints `lamp pair CODE --pin PIN --host --port`, the host's
# own `lamp pair` takes it, and the code is nowhere in the container's output), and the host's own SDK (node, sdk/js) drives
# the lamp through the published door: a gesture and a move of poses, each answered by the body. Exit 0 when all of it held.
#   needs: docker, node 20.11 or newer, curl, python3. Two free ports on 127.0.0.1 (LAMPOS_DOOR_PORT / LAMPOS_PAGE_PORT, else the kernel's).
set -u
IMAGE=${1:?usage: smoke.sh IMAGE}
HERE=$(cd "$(dirname "$0")/../.." && pwd)               # .../lampOS
NAME=lampos-virtual-smoke-$$
FOLDER=$(mktemp -d)   # the host's own keyring (LAMPOS_HOME): this is where a user's program would be paired
freeport() { python3 -c 'import socket; s = socket.socket(); s.bind(("127.0.0.1", 0)); print(s.getsockname()[1])'; }
DOOR=${LAMPOS_DOOR_PORT:-$(freeport)}; PAGE=${LAMPOS_PAGE_PORT:-$(freeport)}; KIT=${LAMPOS_KIT_PORT:-$(freeport)}
user=(); uid=1000; gid=1000
if [ "$(uname -s)" = Linux ]; then uid="$(id -u)"; gid="$(id -g)"; user=(--user "$uid:$gid"); fi
tmp=(--tmpfs "/lamp:rw,mode=0700,uid=$uid,gid=$gid,size=128m" --tmpfs "/run/lampos-tasks:rw,mode=0700,uid=$uid,gid=$gid,size=1m")
fail() { echo "smoke: FAIL: $*" >&2; docker logs "$NAME" 2>&1 | tail -n 25 >&2; exit 1; }
trap 'docker rm -f "$NAME" >/dev/null 2>&1; rm -rf "$FOLDER"' EXIT
chmod 700 "$FOLDER"
docker run -d --init --name "$NAME" ${user[@]+"${user[@]}"} "${tmp[@]}" -e "LAMP_DOOR_PORT=$DOOR" -e "LAMP_PAGE_PORT=$PAGE" -e LAMPOS_VOICE_RELAY_KEY=not-a-key -e LAMPOS_VOICE_RELAY_URL=https://relay.invalid/ai -p "127.0.0.1:$DOOR:$DOOR" -p "127.0.0.1:$PAGE:$PAGE" -p "127.0.0.1:$KIT:8765" "$IMAGE" >/dev/null || fail "docker run"
for _ in $(seq 1 150); do docker logs "$NAME" 2>&1 | grep -q 'Open this on this computer' && break; sleep 0.5; done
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
# The developer kit's `lm` on the host, from this checkout, with no pairing: the bridge in the container on the lamp's real bus and sockets.
lm() { LAMP="127.0.0.1:$KIT" PYTHONPATH="$HERE/dev/python/src:$HERE/dev/python/vendor" python3 -m lamp "$@"; }
for _ in $(seq 1 60); do lm ls --topics >/dev/null 2>&1 && break; sleep 1; done
topics=$(lm ls --topics 2>&1) || fail "lm ls: $topics"
count=$(printf '%s\n' "$topics" | grep -c .)
[ "$count" -ge 10 ] || fail "lm ls lists only $count topics"
lm echo light/state --once --timeout 20 >/dev/null || fail "lm echo light/state: no message"
lm echo expression/state --once --timeout 20 >/dev/null || fail "lm echo expression/state: lamp-expression says nothing"
who=$(lm call eyes/who '{"who":true}' 2>&1) && case "$who" in *null*) ;; *) false;; esac || fail "lm call eyes/who: $who"
lm call actions/tools >/dev/null || fail "lm call actions/tools"
lm call skills/tools >/dev/null || fail "lm call skills/tools"
listed=$(lm call skills/list 2>&1) && case "$listed" in *skills*) ;; *) false;; esac || fail "lm call skills/list: $listed"
same=$(lm call lamp/socket '{"path":"/run/lampos-eyes/who.sock","line":{"who":true}}' 2>&1) && case "$same" in *null*) ;; *) false;; esac || fail "lm call lamp/socket on a lamp's own path: $same"
if out=$(lm fast 'Give me one short desk-break tip.' 2>&1); then fail "think fast answered on a virtual lamp that holds a (dummy) key: $out"; fi
if out=$(lm slow --timeout 20 "Check tomorrow's weather." 2>&1); then fail "think slow answered on a virtual lamp that holds a (dummy) key: $out"; fi
if out=$(lm call apps/deploy '{"name":"x","files":{"main.py":""}}' 2>&1); then fail "a program could be deployed to a virtual lamp that holds a key: $out"; fi
case "$out" in *'relay key'*) ;; *) fail "the deploy refusal does not say why: $out";; esac
if out=$(lm skill push "$HERE/dev/tutorials/skills/celebrate" 2>&1); then fail "a skill could be pushed to a virtual lamp that holds a key: $out"; fi
case "$out" in *'relay key'*) ;; *) fail "the skill push refusal does not say why: $out";; esac
echo "smoke: lm works with no pairing: $count topics, light/state, eyes/who, the tools, the pushed skills, a /run socket; deploying a program and pushing a skill are refused, saying why (this lamp has a dummy key)"
# A program of the user's own pairs as with a REAL lamp: `pair` prints the one command, the host's `lamp pair` takes it. (Retries: lamp-control answers a moment after the page.)
line=""
for _ in $(seq 1 30); do line=$(docker exec "$NAME" node /opt/lampos/lampOS/tools/virtual-lamp/pair.mjs --name smoke 2>/dev/null) && [ -n "$line" ] && break; sleep 1; done
printf '%s' "$line" | grep -qE "^lamp pair [0-9]{8} --pin [0-9a-f]{64} --host 127\.0\.0\.1 --port $DOOR --name smoke\$" || fail "pair did not print the real lamp's command (got: ${line:0:30}...)"
code=$(printf '%s' "$line" | awk '{print $3}'); pin=$(printf '%s' "$line" | awk '{print $5}')
! docker logs "$NAME" 2>&1 | grep -qF -e "$code" -e "$pin" || fail "the pairing code or pin is in the container's output (docker logs)"
[ -d "$HERE/sdk/js/node_modules/ws" ] || (cd "$HERE/sdk/js" && npm install --omit=dev --omit=optional --no-audit --no-fund >/dev/null 2>&1) || fail "npm install in sdk/js"
(cd "$FOLDER" && LAMPOS_HOME="$FOLDER/sdk" node "$HERE/sdk/js/src/cli.js" ${line#lamp } >/dev/null 2>&1) || fail "the host's own \`$(printf '%s' "$line" | cut -c1-24)...\` did not pair"
echo "smoke: paired the way a real lamp is: the printed command, run on the host; the code and pin are not in docker logs"
# The host's own SDK, with the keyring that pairing made.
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
# With NO key the same lamp takes a program and a skill of yours (a second container, the kit's door only).
docker rm -f "$NAME" >/dev/null 2>&1
docker run -d --init --name "$NAME" ${user[@]+"${user[@]}"} "${tmp[@]}" -p "127.0.0.1:$KIT:8765" "$IMAGE" >/dev/null || fail "docker run (no key)"
for _ in $(seq 1 90); do lm call skills/tools >/dev/null 2>&1 && break; sleep 1; done
out=$(lm call apps/deploy '{"name":"hi","files":{"main.py":"aW1wb3J0IGxhbXAKcHJpbnQoImhpIikK"}}' 2>&1) || fail "apps/deploy on a keyless lamp: $out"
sleep 3
out=$(lm call apps/logs '{"name":"hi"}' 2>&1) && case "$out" in *hi*) ;; *) false;; esac || fail "the deployed program did not run: $out"
out=$(lm skill push "$HERE/dev/tutorials/skills/celebrate" 2>&1) || fail "skill push on a keyless lamp: $out"
out=$(lm call skills/list 2>&1) && case "$out" in *celebrate*) ;; *) false;; esac || fail "the pushed skill is not listed: $out"
echo "smoke: with no key: a program deployed and ran, a skill was pushed and is listed"
# And think fast answers with the stand-in's one line, from the CLI page's command and the Python page's call (tutorials 06 and 08).
out=$(lm fast 'Give me one short desk-break tip.' 2>&1) && [ "$out" = "Time for a short walk." ] || fail "lm fast on a keyless lamp: $out"
out=$(LAMP="127.0.0.1:$KIT" PYTHONPATH="$HERE/dev/python/src:$HERE/dev/python/vendor" python3 -c 'import lamp
with lamp.connect(timeout=5):
    print(lamp.think_fast("Reply with the single word Hello.", system="Answer in plain text.", timeout=10))' 2>&1) && [ "$out" = "Time for a short walk." ] || fail "think_fast on a keyless lamp: $out"
docker logs "$NAME" 2>&1 | grep -q 'think fast is a stand-in here' || fail "the start did not say think fast is a stand-in"
echo "smoke: with no key think fast answers the stand-in's line, and the start says so"
plan="Here is a stand-in plan, as no agent runs here. Tomorrow looks sunny, 24 C. This evening, first take a short walk while it is still light. Then cook something simple and eat it away from your desk. Last, read for twenty minutes with the lamp dimmed warm, and go to bed early." # think-standin.mjs's ANSWER
# Think slow too: the bridge's own states from the stand-in's task, its one plan (tutorial 07's command and tutorial 09's call), and the target.
out=$(lm slow --timeout 30 "Check tomorrow's weather." 2>&1) && [ "$(printf '%s\n' "$out" | tr '\n' ' ')" = "queued starting working $plan " ] || fail "lm slow on a keyless lamp: $out"
out=$(LAMP="127.0.0.1:$KIT" PYTHONPATH="$HERE/dev/python/src:$HERE/dev/python/vendor" python3 -c 'import lamp
with lamp.connect(timeout=5):
    print(lamp.think_slow("Reply with one sentence about a short desk break.", timeout=30))' 2>/dev/null) && [ "$out" = "$plan" ] || fail "think_slow on a keyless lamp: $out"
out=$(lm call tasks/call '{"op":"targets"}' --json 2>&1) && case "$out" in *stand-in*) ;; *) false;; esac || fail "tasks/call targets on a keyless lamp: $out"
docker logs "$NAME" 2>&1 | grep -q 'think slow is a stand-in here' || fail "the start did not say think slow is a stand-in"
echo "smoke: with no key think slow answers the stand-in's plan, its states first, and the start says so"
# The keys path as a user that is not 1000 (the image's home belongs to 1000): it must reach lamp-sim, not die in the entrypoint (Reviewer-four's P2).
# (`lamp-sim keys` with no subcommand prints the usage, or since the relay keys the keys file's place; either one means it got to lamp-sim.)
keys_out=$(docker run --rm --user 4242:4242 --tmpfs "/lamp:rw,mode=0700,uid=4242,gid=4242,size=16m" "$IMAGE" keys 2>&1) || true
case "$keys_out" in *usage:*lamp-sim*|*"keys file:"*) echo "smoke: keys reaches lamp-sim as uid 4242";; *) fail "keys as uid 4242 did not reach lamp-sim: $keys_out";; esac
echo "smoke: OK"
