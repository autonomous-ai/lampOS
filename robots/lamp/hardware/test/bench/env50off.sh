# usage: env50off.sh ID IP — factory env at accel 50; on PASS with 4/4 USB, factory reset and power off (no burn-in)
D=$(dirname "$0"); ID=$1; IP=$2; O="-n -o UserKnownHostsFile=/dev/null -o StrictHostKeyChecking=no -o LogLevel=ERROR -o ConnectTimeout=6"; H=orangepi@$IP
bash "$D/frun50.sh" $ID $IP </dev/null | tail -8
s=$(sshpass -p orangepi ssh $O $H "echo orangepi | sudo -S -p '' cat /var/lib/lamp-test/factory-run.status" 2>/dev/null)
u=$(sshpass -p orangepi ssh $O $H 'lsusb | grep -cE "01da:5875|0d8c:0014|1a86:55d3|4c4a:4155"' 2>/dev/null)
echo "factory: $s  usb: $u/4"
[[ $s == PASS* && $u == 4 ]] || { echo "STOPPED: left on, not reset"; exit 1; }
sshpass -p orangepi ssh $O $H 'P(){ echo orangepi | sudo -S -p "" "$@"; }; h=$(hostname); [ "$h" = lamp-'$ID' ] || { echo "wrong host $h"; exit 1; }; P systemctl stop lampos-setup-done.path; P systemctl stop lampos.target $(systemctl show lampos.target -p ConsistsOf --value); P systemd-run --no-block --collect --unit=lamp-setup-wipe --property=Type=oneshot /opt/lampOS/setup/current/lamp-setup reset-now --plan /etc/lampOS/setup/reset-plan.json --enable >/dev/null 2>&1; echo "$h reset-started"' 2>&1 | tail -1
bash "$D/rstoff.sh" $ID $IP </dev/null
