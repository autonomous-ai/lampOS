# usage: finish.sh ID IP — burn-in, record it, then reset and power off. Stops on anything but a heat-only failure.
D=$(dirname "$0"); ID=$1; IP=$2
O="-n -o UserKnownHostsFile=/dev/null -o StrictHostKeyChecking=no -o LogLevel=ERROR -o ConnectTimeout=6"; H=orangepi@$IP
bash "$D/burn.sh" $ID $IP </dev/null || { echo "STOPPED: burn-in did not run"; exit 1; }
r=$(sshpass -p orangepi ssh $O $H 'P(){ echo orangepi | sudo -S -p "" "$@"; }; P jq -r "[.verdict,.memory.status,.storage.status,.thermal.status,.thermal.peak_c]|@tsv" /var/lib/autonomous/burn-in.json; lsusb | grep -cE "01da:5875|0d8c:0014|1a86:55d3|4c4a:4155"' 2>/dev/null)
read -r v mem sd th peak usb <<<"$(echo $r)"
echo "parsed: verdict=$v memory=$mem storage=$sd thermal=$th peak=$peak usb=$usb/4"
[ "$mem" = PASS ] && [ "$sd" = PASS ] && [ "$usb" = 4 ] && [ -n "$peak" ] || { echo "STOPPED: left on, not reset"; exit 1; }
n=$(sshpass -p orangepi ssh $O $H 'P(){ echo orangepi | sudo -S -p "" "$@"; }; P bash /home/orangepi/factory-run.sh note '$ID' BURN_IN='$v' BURN_IN_PEAK_C='$peak'; P grep -E "^BURN_IN" /var/lib/lamp-test/factory.env | tr "\n" " "' 2>/dev/null); echo "record: $n"
sshpass -p orangepi ssh $O $H 'P(){ echo orangepi | sudo -S -p "" "$@"; }; h=$(hostname); [ "$h" = lamp-'$ID' ] || { echo "wrong host $h"; exit 1; }; P systemctl stop lampos-setup-done.path; P systemctl stop lampos.target $(systemctl show lampos.target -p ConsistsOf --value); P systemd-run --no-block --collect --unit=lamp-setup-wipe --property=Type=oneshot /opt/lampOS/setup/current/lamp-setup reset-now --plan /etc/lampOS/setup/reset-plan.json --enable >/dev/null 2>&1; echo "$h reset-started"' 2>&1 | tail -1
bash "$D/rstoff.sh" $ID $IP </dev/null
