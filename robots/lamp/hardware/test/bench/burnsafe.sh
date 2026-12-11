# usage: burnsafe.sh ID IP — stop lampOS, burn-in; reset + off only if memory and storage PASS (heat-only fail accepted)
D=$(dirname "$0"); ID=$1; IP=$2; O="-o UserKnownHostsFile=/dev/null -o StrictHostKeyChecking=no -o LogLevel=ERROR -o ConnectTimeout=8"
sshpass -p orangepi scp $O "$D/stoplampos.sh" orangepi@$IP:/home/orangepi/ && sshpass -p orangepi ssh -n $O orangepi@$IP "echo orangepi | sudo -S -p '' bash /home/orangepi/stoplampos.sh" | tail -2
echo "temp before: $(sshpass -p orangepi ssh -n $O orangepi@$IP 'echo $(( $(cat /sys/class/thermal/thermal_zone0/temp)/1000 ))') C"
out=$(bash "$D/burn.sh" $ID $IP 2>&1); echo "$out" | grep -E "PASS|FAIL|STOPPED|parsed|usb" | tail -8
j=$(echo "$out" | grep '^{"verdict"' | tail -1); u=$(echo "$out" | grep -c '^usb: 4/4')
if [[ $j == *'"memory":"PASS"'* && $j == *'"storage":"PASS"'* && $u -ge 1 ]] && { [[ $j == '{"verdict":"PASS"'* ]] || [[ $j == *'"thermal":{"status":"FAIL"'* ]]; }; then
  echo "SAFE: resetting and powering off"; bash "$D/rst.sh" $ID $IP 2>&1 | tail -6
else echo "NOT SAFE: left on, not reset"; fi
