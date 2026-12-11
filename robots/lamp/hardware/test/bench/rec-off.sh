# usage: rec-off.sh ID IP VERDICT PEAK — record the burn-in, then rst.sh (SEN63C gate, guarded reset, power off)
D=$(dirname "$0"); ID=$1; IP=$2
O="-n -o UserKnownHostsFile=/dev/null -o StrictHostKeyChecking=no -o LogLevel=ERROR -o ConnectTimeout=6"; H=orangepi@$IP
sshpass -p orangepi ssh $O $H 'P(){ echo orangepi | sudo -S -p "" "$@"; }; h=$(hostname); [ "$h" = lamp-'$ID' ] || { echo "wrong host $h"; exit 1; }; P bash /home/orangepi/factory-run.sh note '$ID' BURN_IN='$3' BURN_IN_PEAK_C='$4'; echo "record: $(P grep -E "^BURN_IN" /var/lib/lamp-test/factory.env | tr "\n" " ")"' 2>&1 | tail -1
bash "$D/rst.sh" $ID $IP </dev/null
