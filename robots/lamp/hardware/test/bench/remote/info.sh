#!/bin/bash
# info.sh — run on a lamp over ssh (bash -s): one line describing its factory state
h=$(hostname); case $h in lamp-*) ;; *) echo "NOTLAMP|$h"; exit 0;; esac
P(){ echo orangepi | sudo -S -p "" "$@"; }
E=/var/lib/lamp-test/factory.env
up=$(cut -d. -f1 /proc/uptime)
st=$(P cat /var/lib/lamp-test/factory-run.status 2>/dev/null | head -1 | tr '|' '/' | cut -c1-80)
r=; ate=0; blk=0; ship=0; bi=
if P test -s $E; then
  r=$(P grep '^RESULT_UNSET=' $E | tail -1 | cut -d= -f2- | cut -c1-4)
  at=$(P grep '^RESULT_UNSET_AT=' $E | tail -1 | cut -d= -f2-)
  [ -n "$at" ] && ate=$(date -d "$at" +%s 2>/dev/null || echo 0)
  P grep -qE '^SERVO_STRESS(_RERUN[0-9]*|_VERDICT)?=FAIL' $E && blk=1
  P grep -q '^SHIP_VERDICT=lead ships' $E && { ship=1; blk=0; }
  bi=$(P grep '^BURN_IN=' $E | tail -1 | cut -d= -f2- | cut -c1-4)
fi
busy=$(systemctl list-units --state=active,activating --no-legend 'factory-run*' 'servo-stress*' 'lamp-burn-in*' 'stress-*' 'ss-*' 'lamp-setup-wipe*' 'ts-setup*' 2>/dev/null | wc -l)
setup=0; test -e /var/lib/lampos-setup/done && setup=1
echo "LAMP|$h|$up|$r|$ate|$blk|$ship|$bi|$busy|$setup|$st"
