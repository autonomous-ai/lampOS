#!/bin/bash
# reset.sh ID MODE — run on a lamp over ssh (bash -s -- ID MODE): factory reset, the one way every
# bench reset goes. MODE pass: factory record PASS; ship: PASS or the lead's ship verdict; any: the
# lead's order for a lamp that is not PASS. As tools/factory-run.sh does, the path unit and every
# lampOS part must stop first (a part writing as it stops wrote back into what the reset had just
# emptied, lamp-29e7 on 26 Oct); if one does not, nothing is reset. Prints one RESET| line.
ID=$1; MODE=$2; E=/var/lib/lamp-test/factory.env
P(){ echo orangepi | sudo -S -p "" "$@"; }
no(){ echo "RESET|refused|$*"; exit 1; }
h=$(hostname); [ "$h" = "lamp-$ID" ] || no "wrong host $h, not lamp-$ID"
case $MODE in
  pass) P grep -q '^RESULT_UNSET=PASS' $E || no "factory record not PASS";;
  ship) P grep -q '^RESULT_UNSET=PASS' $E || P grep -q '^SHIP_VERDICT=lead ships' $E || no "not PASS and no ship verdict";;
  any) ;;
  *) no "unknown mode '$MODE'";;
esac
parts=$(systemctl show -p ConsistsOf --value lampos.target) || no "lampOS parts could not be read to stop them"
P systemctl stop lampos-setup-done.path || no "lampos-setup-done.path did not stop: not reset"
# shellcheck disable=SC2086  # the parts are a space-separated unit list
P systemctl stop lampos.target $parts || no "lampOS did not stop: not reset"
P systemctl reset-failed lamp-setup-wipe 2>/dev/null
P systemd-run --no-block --collect --unit=lamp-setup-wipe --property=Type=oneshot \
  /opt/lampOS/setup/current/lamp-setup reset-now --plan /etc/lampOS/setup/reset-plan.json --enable >/dev/null 2>&1 \
  || no "the reset unit did not start: hold the button 5 s"
echo "RESET|started|$h"
