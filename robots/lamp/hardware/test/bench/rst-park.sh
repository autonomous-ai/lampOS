# usage: rst-park.sh ID IP — the lead's "reset and turn it off" for a lamp whose factory record is not PASS:
# SEN63C recorded (not a gate), a note in factory.env, factory reset, then rstoff-park (hotspot check, power off)
D=$(dirname "$0"); ID=$1; IP=$2; O="-n -o UserKnownHostsFile=/dev/null -o StrictHostKeyChecking=no -o LogLevel=ERROR -o ConnectTimeout=6"; H=orangepi@$IP
bash "$D/sengate.sh" $ID $IP
sshpass -p orangepi ssh $O $H 'P(){ echo orangepi | sudo -S -p "" "$@"; }; h=$(hostname); [ "$h" = lamp-'$ID' ] || { echo "wrong host $h"; exit 1; }; P bash /home/orangepi/factory-run.sh note '$ID' "RESET_OFF=$(date "+%F %T") reset and powered off on the lead order; factory record left as is" >/dev/null 2>&1; P grep -E "^RESULT_UNSET=" /var/lib/lamp-test/factory.env | cut -c1-120' 2>&1 | tail -1
bash "$D/reset-lamp.sh" $ID $IP any || exit 1
bash "$D/rstoff-park.sh" $ID $IP </dev/null
