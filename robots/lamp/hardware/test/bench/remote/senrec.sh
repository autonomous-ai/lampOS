#!/bin/bash
# senrec.sh ID — run on a lamp (bash -s -- ID) after /tmp/sen63c-check.py is copied: check the
# SEN63C, note it in factory.env, send it to the API, print one line SENREC|PASS or FAIL|text|sent
ID=$1; P(){ echo orangepi | sudo -S -p "" "$@"; }
[ "$(hostname)" = "lamp-$ID" ] || { echo "SENREC|FAIL|wrong host $(hostname)|"; exit 0; }
E=/var/lib/lamp-test/factory.env
out=$(P python3 /tmp/sen63c-check.py 2>&1); rc=$?
line=$(sed -n 's/^RECORD SEN63C=//p' <<<"$out" | tail -1); [ -n "$line" ] || line="FAIL check crashed: $(tail -1 <<<"$out" | cut -c1-120)"
P bash /home/orangepi/factory-run.sh note "$ID" "SEN63C=$line" >/dev/null 2>&1
g(){ P grep -m1 "^$1=" $E | cut -d= -f2-; }
v=${line%% *}; ov=pass; [ "$v" = PASS ] && [ $rc = 0 ] || { ov=fail; v=FAIL; }
jq -nc --arg w "$(g MAC_WLAN0)" --arg e "$(g MAC_END0)" --arg b "$(g BUILD)" --arg r "$line" '{MAC_WLAN0:$w, MAC_END0:$e, BUILD:$b, result:$r}' > /tmp/sen.json
sent=$(P env DEVICE_TESTS_BUILD="$(g BUILD)" bash /tmp/dt.sh check sen63c $ov /tmp/sen.json 2>&1 | tail -1 | cut -c1-60)
echo "SENREC|$v|${line#* }|$sent"
