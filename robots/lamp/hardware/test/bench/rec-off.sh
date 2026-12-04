# usage: rec-off.sh ID IP VERDICT PEAK — record the burn-in, reset, power off
D=$(dirname "$0"); ID=$1; IP=$2
O="-n -o UserKnownHostsFile=/dev/null -o StrictHostKeyChecking=no -o LogLevel=ERROR -o ConnectTimeout=6"; H=orangepi@$IP
sshpass -p orangepi ssh $O $H 'P(){ echo orangepi | sudo -S -p "" "$@"; }; h=$(hostname); [ "$h" = lamp-'$ID' ] || { echo "wrong host $h"; exit 1; }; P bash /home/orangepi/factory-run.sh note '$ID' BURN_IN='$3' BURN_IN_PEAK_C='$4'; echo "record: $(P grep -E "^BURN_IN" /var/lib/lamp-test/factory.env | tr "\n" " ")"; P systemctl stop lampos-setup-done.path; P systemctl stop lampos.target $(systemctl show lampos.target -p ConsistsOf --value); P systemd-run --no-block --collect --unit=lamp-setup-wipe --property=Type=oneshot /opt/lampOS/setup/current/lamp-setup reset-now --plan /etc/lampOS/setup/reset-plan.json --enable >/dev/null 2>&1; echo "$h reset-started"' 2>&1 | tail -2
bash "$D/rstoff.sh" $ID $IP </dev/null
