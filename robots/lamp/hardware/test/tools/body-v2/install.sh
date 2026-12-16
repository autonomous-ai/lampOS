#!/bin/bash
# install.sh ID on|off|status — on the lamp, as root: lamp body v2 (README.md beside this file). put.sh sends it there
# from the Mac with the lamp-body built from this branch. HANDS OFF the lamp for on and off: the arm moves.
#
# on:     the v2 stand from THIS lamp's own rest pose (lamp.env, as the factory run wrote it) and the offsets below, then
#         the v2 lamp-body in place of lampOS's, through one drop-in. lamp-body not well after 20 s: all of it undone.
# off:    the drop-in deleted, lampOS's own lamp-body and lamp.env again.
# lampOS's files and lamp.env are never changed. While v2 is on, the lamp's updates are held: lampOS refuses a lamp-body
# with a start command of its own. To update: off, let it update, build this branch on the new lampOS, on again.
set -u
ID=${1:-}; DO=${2:-}; HERE=$(cd "$(dirname "$0")" && pwd)
D=/opt/hw-first/body-v2; CONF=/etc/systemd/system/lamp-body.service.d/zz-hw-body-v2.conf; ENV_FILE=/etc/lampOS/body/lamp.env
LOWER_SHOULDER=431 LOWER_ELBOW=1 LOWER_PITCH=-994   # the lower stand from rest, posed by the hardware lead (14 Dec 2026)
fail() { echo "BODY_V2=FAIL: $*"; exit 1; }
[ "$(id -u)" = 0 ] || fail "run as root"
[ "$(hostname)" = "lamp-$ID" ] || fail "this lamp is $(hostname), not lamp-$ID"
well() {   # lamp-body active for 20 s with no restart
  local r; for _ in $(seq 20); do systemctl -q is-active lamp-body && break; sleep 0.5; done
  r=$(systemctl show lamp-body -p NRestarts --value); sleep 20
  systemctl -q is-active lamp-body && [ "$(systemctl show lamp-body -p NRestarts --value)" = "$r" ]
}
back() { rm -f "$CONF"; systemctl daemon-reload; systemctl reset-failed lamp-body 2>/dev/null; systemctl restart lamp-body; }
case $DO in
on)
  [ -e /var/lib/lampos-update/journal.json ] && fail "an update is under way: wait for it"
  systemctl -q is-active factory-run && fail "a factory run is on: wait for it"
  [ -f "$ENV_FILE" ] || fail "no $ENV_FILE: the factory run (calibration, stand) comes first"
  runs=$(jq -r .installed.commit /var/lib/lampos-update/state.json) built=$(cat "$HERE/lamp-body.commit" 2>/dev/null)
  [ -n "$built" ] && [ "$built" = "$runs" ] || fail "this lamp-body is built on lampOS ${built:-unknown}, the lamp runs $runs: build it on that one"
  IFS=, read -r pitch roll yaw <<<"$(grep -oE -- '--home [0-9,]+' "$ENV_FILE" | cut -d' ' -f2)"
  IFS=, read -r shoulder elbow <<<"$(grep -oE -- '--folded-arm [0-9,]+' "$ENV_FILE" | cut -d' ' -f2)"
  [ -n "${pitch:-}" ] && [ -n "${roll:-}" ] && [ -n "${yaw:-}" ] && [ -n "${shoulder:-}" ] && [ -n "${elbow:-}" ] \
    && grep -qE -- '--stand [0-9,]+' "$ENV_FILE" || fail "no --home, --folded-arm and --stand in $ENV_FILE"
  stand=$((pitch + LOWER_PITCH)),$roll,$yaw,$((shoulder + LOWER_SHOULDER)),$((elbow + LOWER_ELBOW))
  unit=$(systemctl show lamp-body -p FragmentPath --value); start=$(grep '^ExecStart=/' "$unit" | tail -1)
  case $start in *'/lamp-body '*'$BODY_POSES'*) ;; *) fail "lamp-body's start line is not as expected in $unit";; esac
  mkdir -p "$D" "${CONF%/*}"; install -m 755 "$HERE/lamp-body" "$D/lamp-body.new" && mv "$D/lamp-body.new" "$D/lamp-body" || fail "lamp-body not copied"
  grep '^BODY_POSES=' "$ENV_FILE" | sed -E "s/--stand [0-9,]+/--stand $stand/" > "$D/stand.env"; chmod 644 "$D/stand.env"; echo "$built" > "$D/lamp-body.commit"
  { echo "# Lamp body v2 (hw-first/lamp-body-v2, tools/body-v2/install.sh): a lamp-body from that branch, the lower stand, servos"
    echo "# let go at rest. Off again: install.sh $ID off, or delete this file, daemon-reload and restart lamp-body."
    echo "[Service]"; echo "EnvironmentFile=$D/stand.env"; echo "Environment=LAMP_BODY_REST_LETS_GO=on"; echo "ExecStart="
    echo "ExecStart=$D/lamp-body ${start#* }"; } > "$CONF"
  systemctl daemon-reload; systemctl reset-failed lamp-body 2>/dev/null; systemctl restart lamp-body
  if ! well; then
    why=$(journalctl -u lamp-body -o cat --no-pager -n 40 | grep -iE 'error|panic|refus|outside|fail' | tail -1 | cut -c1-240); back
    fail "lamp-body was not well on v2 and lampOS's own is back: ${why:-see journalctl -u lamp-body}"
  fi
  echo "BODY_V2=on: stand $stand (pitch,roll,yaw,shoulder,elbow), servos let go at rest, updates held" ;;
off) back; well || fail "lampOS's own lamp-body is not well: journalctl -u lamp-body"; echo "BODY_V2=off: lampOS's own lamp-body, updates free" ;;
status) if [ -f "$CONF" ]; then echo "BODY_V2=on: $(grep -oE -- '--stand [0-9,]+' "$D/stand.env")"; else echo "BODY_V2=off"; fi; echo "lamp-body $(systemctl is-active lamp-body), restarts $(systemctl show lamp-body -p NRestarts --value)" ;;
*) echo "usage: $0 ID on|off|status"; exit 2 ;;
esac
