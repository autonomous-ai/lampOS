# wait until lamp-body has the arm folded, then log its warmth every 2 min for 20 min
O="-o UserKnownHostsFile=/dev/null -o StrictHostKeyChecking=no -o LogLevel=ERROR -o ConnectTimeout=8"; H=orangepi@$1
last(){ sshpass -p orangepi ssh -n $O $H "echo orangepi | sudo -S -p '' journalctl -u lamp-body -n 40 --no-pager -o short | grep warmth | tail -1" 2>/dev/null | sed -E 's/.*(..:..:..) .*(stand [0-9.]+).*(loads \[[0-9, ]*\]).*(warmth \[[0-9, ]*\]).*/\1 \2 arm \3 \4/'; }
cpu(){ sshpass -p orangepi ssh -n $O $H 'echo $(( $(cat /sys/class/thermal/thermal_zone1/temp)/1000 ))' 2>/dev/null; }
echo "$(date +%T) waiting for the fold (stand 0.00)"
for i in $(seq 360); do l=$(last); case "$l" in *"stand 0.00"*) break;; esac; sleep 20; done
echo "$(date +%T) folded: $l cpu $(cpu) C"
for i in $(seq 10); do sleep 120; echo "$(date +%T) $(last) cpu $(cpu) C"; done
