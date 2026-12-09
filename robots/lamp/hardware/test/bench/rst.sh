# usage: rst.sh ID IP — factory reset (lamp already PASS), then rstoff (hotspot check and power off)
D=$(dirname "$0"); ID=$1; IP=$2; O="-n -o UserKnownHostsFile=/dev/null -o StrictHostKeyChecking=no -o LogLevel=ERROR -o ConnectTimeout=6"; H=orangepi@$IP
bash "$D/sengate.sh" $ID $IP || { echo "VERDICT: SEN63C FAIL, not reset"; exit 1; }
bash "$D/reset-lamp.sh" $ID $IP pass || exit 1
bash "$D/rstoff.sh" $ID $IP </dev/null
