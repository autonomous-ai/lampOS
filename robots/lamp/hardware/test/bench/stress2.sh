O="-o UserKnownHostsFile=/dev/null -o StrictHostKeyChecking=no -o LogLevel=ERROR -o ConnectTimeout=15"
L="6baf:100.126.1.109 2871:100.73.129.85"
R(){ sshpass -p orangepi ssh -n $O orangepi@$1 "echo orangepi | sudo -S -p '' sh -c '$2'" 2>/dev/null; }
S=$(mktemp -d)
while :; do
  all=1
  for p in $L; do id=${p%%:*}; ip=${p#*:}
    [ -e $S/$id.done ] && continue; all=0
    l=$(R $ip "grep -E \"cycle [0-9]*0 at|STOP|RESULT|NOT folded\" /var/lib/lamp-test/servo-stress.log | tail -1")
    [ -n "$l" ] && [ "$l" != "$(cat $S/$id.seen 2>/dev/null)" ] && { echo "$id $l"; echo "$l" > $S/$id.seen; }
    case "$l" in *RESULT*) touch $S/$id.done; echo "$id body: $(R $ip "sleep 5; systemctl is-active lamp-body")";; esac
  done
  [ $all = 1 ] && break; sleep 120
done
echo "=== stress done $(date +%T); monitoring idle for 1 h ==="
for i in $(seq 6); do sleep 600
  for p in $L; do id=${p%%:*}; ip=${p#*:}
    w=$(R $ip "journalctl -u lamp-body -n 60 --no-pager -o short | grep warmth | tail -1" | sed -E "s/.*(..:..:..) lamp.*(stand [0-9.]+).*(loads \[[0-9, ]*\]).*(warmth \[[0-9, ]*\]).*/\1 \2 arm \3 \4/")
    c=$(R $ip "echo \$((\$(cat /sys/class/thermal/thermal_zone1/temp)/1000))")
    echo "$(date +%H:%M) $id ${w:-no reading} cpu ${c:-?} C body $(R $ip "systemctl is-active lamp-body")"
  done
done
echo "=== monitoring done $(date +%T) ==="
