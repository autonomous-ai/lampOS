# usage: skipoff.sh ID IP — skip the burn-in (recorded SKIPPED), then rst.sh (SEN63C gate, guarded reset, power off)
D=$(dirname "$0"); ID=$1; IP=$2; O="-n -o UserKnownHostsFile=/dev/null -o StrictHostKeyChecking=no -o LogLevel=ERROR -o ConnectTimeout=6"; H=orangepi@$IP
sshpass -p orangepi ssh $O $H 'P(){ echo orangepi | sudo -S -p "" "$@"; }; P systemctl stop lamp-burn-in 2>/dev/null; P pkill -x stress; P pkill -x memtester; P bash /home/orangepi/factory-run.sh note '$ID' "BURN_IN=SKIPPED internal-use lamp (hardware lead, 19 Nov)" >/dev/null; P grep -E "^BURN_IN|^RESULT_UNSET" /var/lib/lamp-test/factory.env; echo "usb $(lsusb | grep -cE "01da:5875|0d8c:0014|1a86:55d3|4c4a:4155")/4"'
bash "$D/rst.sh" $ID $IP </dev/null
