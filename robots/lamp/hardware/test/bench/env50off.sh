# usage: env50off.sh ID IP — factory env at accel 50; on PASS with 4/4 USB, rst.sh (SEN63C gate, guarded reset, power off; no burn-in)
D=$(dirname "$0"); ID=$1; IP=$2; O="-n -o UserKnownHostsFile=/dev/null -o StrictHostKeyChecking=no -o LogLevel=ERROR -o ConnectTimeout=6"; H=orangepi@$IP
bash "$D/frun50.sh" $ID $IP </dev/null | tail -8; [ "${PIPESTATUS[0]}" = 0 ] || { echo "STOPPED: the factory run did not start: left on, not reset"; exit 1; }
s=$(sshpass -p orangepi ssh $O $H "echo orangepi | sudo -S -p '' cat /var/lib/lamp-test/factory-run.status" 2>/dev/null)
u=$(sshpass -p orangepi ssh $O $H 'lsusb | grep -cE "01da:5875|0d8c:0014|1a86:55d3|4c4a:4155"' 2>/dev/null)
echo "factory: $s  usb: $u/4"
[[ $s == PASS* && $u == 4 ]] || { echo "STOPPED: left on, not reset"; exit 1; }
bash "$D/rst.sh" $ID $IP </dev/null
